// The Android host of the rbx studio.
//
// It extends [GameActivity] (androidx.games:games-activity, resolved from
// Maven by xbuild's Gradle project — see ../manifest.yaml), whose
// `onCreate` loads `librbx_android.so` and calls `initializeNativeCode`
// there before anything else: that Rust function starts the editor's
// render thread (gpui-pre-mobile's host-driven entry point) and opens no
// window of its own.
//
// What this Activity adds on top of the base class:
//
//  * A second `SurfaceHolder.Callback` beside GameActivity's own, which
//    hands every `Surface` (with the display's density) to the host —
//    GameActivity's native surface callbacks are inert no-ops in Rust, and
//    Kotlin reading the holder is simpler than Rust parsing the callback.
//  * Touch and key events, parsed here and passed as plain values; the
//    base class's own `onTouchEventNative`/`onKeyDownNative` are never
//    reached (and inert if they were).
//  * The IME: a 1x1 [EditText] with a real [InputConnection] that mirrors
//    the focused field (text around the caret, selection, composing
//    region), the way GameTextInput does, so the keyboard can compose,
//    autocorrect and suggest as in any text field. Rust asks for it by
//    calling back into this Activity's `gpuiShowKeyboard` & co.
//
// The native methods live in the rbx_android crate: `src/bridge.rs`
// (MainActivity_* — this class) and `src/game_activity.rs`
// (GameActivity_* — the base class). Keep names and signatures in sync.

package io.github.chteau.rbxnative

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import java.io.File
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.TextWatcher
import android.view.KeyEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.ViewGroup
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputConnectionWrapper
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity

class MainActivity : GameActivity() {

    /** The software keyboard's proxy, non-null once shown the first time. */
    private var input: InputProxy? = null

    /**
     * How much the logical viewport is zoomed out from Android's own dp:
     * the window's logical size is the physical surface divided by the
     * scale passed with it. The editor has a touch layout sized in dp now
     * (48dp targets, bottom tabs on a phone), so it runs at 1f; larger
     * values would fit more but shrink every target. Touches divide by the
     * same scale, so input stays aligned.
     */
    private val desktopZoom = 1f

    /** Hands surfaces to the editor's render thread, beside GameActivity's
     *  own callback (whose Rust side is inert). */
    private val surfaceCallback = object : SurfaceHolder.Callback {
        override fun surfaceCreated(holder: SurfaceHolder) {
            forward(holder)
        }

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            // A repeat of the surface the host already holds is a resize,
            // which is how the host treats it.
            forward(holder)
        }

        override fun surfaceDestroyed(holder: SurfaceHolder) {
            // Blocks until the render thread has let the surface go, which
            // is what the framework expects before returning.
            nativeSurfaceDestroyed()
        }

        private fun forward(holder: SurfaceHolder) {
            val surface: Surface? = holder.surface
            if (surface == null || !surface.isValid) return
            // The density the surface's logical pixels scale by, divided by
            // the desktop zoom above: the host opens GPUI's window scaled by
            // it and expects touches in physical pixels, which onTouchEvent
            // forwards unscaled.
            nativeSurfaceCreated(surface, resources.displayMetrics.density / desktopZoom)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before GameActivity starts the native side, which decides the
        // graphics API from (among other things) how the last run ended:
        // a crash while measuring an API rules it out, a force-stop doesn't.
        // Loading the library here first is harmless; GameActivity's own
        // load is then a no-op.
        System.loadLibrary("rbx_android")
        nativeLastExit(lastExitReason())
        // The updater checks over Wi-Fi only unless told otherwise.
        nativeNetwork(onUnmeteredNetwork())
        super.onCreate(savedInstanceState)
        // GameActivity's onCreate has loaded the library, run
        // initializeNativeCode (the render thread is starting), and built
        // its InputEnabledSurfaceView; watch that surface's holder.
        val view = mSurfaceView ?: return
        view.holder.addCallback(surfaceCallback)
        // The window spans the whole screen, under the status and navigation
        // bars, so the surface is inset by them (and by a cutout, and by the
        // software keyboard while it is up) to keep the editor's top and
        // bottom rows uncovered. The surface then resizes, which the host
        // takes as a window resize.
        ViewCompat.setOnApplyWindowInsetsListener(view) { v, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            val params = v.layoutParams as ViewGroup.MarginLayoutParams
            params.setMargins(bars.left, bars.top, bars.right, maxOf(bars.bottom, ime.bottom))
            v.layoutParams = params
            insets
        }
    }

    override fun onStart() {
        super.onStart()
        // The device's heat, which the editor's low-end settings step the
        // 3D view down by (API 29+; older phones report nothing).
        if (Build.VERSION.SDK_INT >= 29) {
            val power = getSystemService(POWER_SERVICE) as PowerManager
            nativeThermal(power.currentThermalStatus)
            power.addThermalStatusListener(
                thermalListener as PowerManager.OnThermalStatusChangedListener
            )
        }
    }

    override fun onStop() {
        if (Build.VERSION.SDK_INT >= 29) {
            (getSystemService(POWER_SERVICE) as PowerManager)
                .removeThermalStatusListener(
                    thermalListener as PowerManager.OnThermalStatusChangedListener
                )
        }
        super.onStop()
    }

    private val thermalListener: Any? = if (Build.VERSION.SDK_INT >= 29) {
        PowerManager.OnThermalStatusChangedListener { nativeThermal(it) }
    } else null

    override fun onDestroy() {
        mSurfaceView?.holder?.removeCallback(surfaceCallback)
        super.onDestroy()
    }

    // ── Settings › Layout › Orientation ─────────────────────────────────

    /**
     * Landscape (6, either side), portrait (7, either way up) or the
     * system's own rotation (13): the editor's setting, from Rust on any
     * thread. The manifest starts the app in landscape.
     */
    fun gpuiSetOrientation(code: Int) {
        runOnUiThread { requestedOrientation = code }
    }

    // ── the in-app updater's install (rbx_studio's updater) ─────────────

    /**
     * Installs the APK the updater downloaded and checked, through a
     * PackageInstaller session; Android then shows its own confirmation.
     * Called from Rust on any thread. Returns null once the session is
     * committed, "unknown-sources" after opening the screen where the user
     * allows installs from this app (the first time), or an error.
     */
    fun gpuiInstallApk(path: String): String? {
        if (!packageManager.canRequestPackageInstalls()) {
            runOnUiThread {
                startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:$packageName")
                    )
                )
            }
            return "unknown-sources"
        }
        return try {
            val apk = File(path)
            val installer = packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL
            )
            params.setAppPackageName(packageName)
            params.setSize(apk.length())
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                apk.inputStream().use { input ->
                    session.openWrite("rbxnative.apk", 0, apk.length()).use { output ->
                        input.copyTo(output)
                        session.fsync(output)
                    }
                }
                // The session's result comes back to this (singleTask)
                // Activity's onNewIntent, which shows Android's
                // confirmation when the installer asks for it.
                val status = Intent(this, MainActivity::class.java).setAction(INSTALL_STATUS)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                session.commit(PendingIntent.getActivity(this, id, status, flags).intentSender)
            }
            null
        } catch (error: Exception) {
            error.toString()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action != INSTALL_STATUS) return
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            @Suppress("DEPRECATION")
            val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
            startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            android.util.Log.w(
                "rbxstudio",
                "update install: " + intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
            )
        }
    }

    /// Whether the active network is unmetered (Wi-Fi, Ethernet).
    private fun onUnmeteredNetwork(): Boolean {
        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as android.net.ConnectivityManager
        return try {
            manager.getNetworkCapabilities(manager.activeNetwork)
                ?.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true
        } catch (error: Exception) {
            false
        }
    }

    /// `ApplicationExitInfo.getReason()` of this app's previous process,
    /// or -1 where the system keeps no record (before Android 11).
    private fun lastExitReason(): Int {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return -1
        val manager = getSystemService(Context.ACTIVITY_SERVICE) as android.app.ActivityManager
        return try {
            manager.getHistoricalProcessExitReasons(packageName, 0, 1)
                .firstOrNull()?.reason ?: -1
        } catch (error: Exception) {
            -1
        }
    }

    // ── input ────────────────────────────────────────────────────────────

    override fun onTouchEvent(event: android.view.MotionEvent): Boolean {
        return forward(event)
    }

    override fun onGenericMotionEvent(event: android.view.MotionEvent): Boolean {
        return forward(event)
    }

    private fun forward(event: android.view.MotionEvent): Boolean {
        // Not calling super: GameActivity would only relay to its inert
        // native stub. The return value tells the framework whether the
        // editor consumed the touch (it says false when a platform view
        // should handle it instead).
        val count = event.pointerCount
        if (count == 0) return false
        // The Activity gets touches in window coordinates; the surface sits
        // inset from the window's corner (see onCreate).
        val origin = IntArray(2)
        mSurfaceView?.getLocationInWindow(origin)
        val ids = IntArray(count)
        val xs = FloatArray(count)
        val ys = FloatArray(count)
        for (i in 0 until count) {
            ids[i] = event.getPointerId(i)
            // Physical pixels from the surface's corner: the host divides by
            // the density to get GPUI's logical pixels.
            xs[i] = event.getX(i) - origin[0]
            ys[i] = event.getY(i) - origin[1]
        }
        return nativeMotion(event.actionMasked, event.actionIndex, ids, xs, ys)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        // Forwarded first, then the super chain, so the system's own
        // handling (Back, volume) still runs.
        nativeKey(keyCode, 0, event.metaState)
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        nativeKey(keyCode, 1, event.metaState)
        return super.onKeyUp(keyCode, event)
    }

    override fun onResume() {
        super.onResume()
        nativeResumed()
    }

    override fun onPause() {
        nativePaused()
        super.onPause()
    }

    // ── the IME, as gpui-pre-mobile expects it ───────────────────────────
    //
    // Called from Rust (jni::show_keyboard_android & co.) with a session id
    // that every nativeIme call echoes back, so updates from a keyboard
    // that was already dismissed are dropped.

    fun gpuiShowKeyboard(keyboardType: Int, session: Long) {
        runOnUiThread {
            if (input == null) {
                input = InputProxy()
                input!!.setAlpha(0f)
                input!!.setPadding(0, 0, 0, 0)
                addContentView(input, ViewGroup.LayoutParams(1, 1))
            }
            input!!.reset(session)
            var type = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            when (keyboardType) {
                1 -> type = InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                2 -> type = InputType.TYPE_CLASS_PHONE
                3 -> type = InputType.TYPE_CLASS_NUMBER
                4 -> type = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
                5 -> type = InputType.TYPE_CLASS_NUMBER or
                    InputType.TYPE_NUMBER_FLAG_DECIMAL
            }
            input!!.inputType = type
            input!!.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
            input!!.requestFocus()
            val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            imm.restartInput(input)
            imm.showSoftInput(input, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    fun gpuiHideKeyboard(session: Long) {
        runOnUiThread {
            val input = this.input ?: return@runOnUiThread
            input.reset(session)
            val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            imm.hideSoftInputFromWindow(input.windowToken, 0)
            input.clearFocus()
        }
    }

    fun gpuiResetComposition(session: Long) {
        runOnUiThread {
            val input = this.input ?: return@runOnUiThread
            input.reset(session)
            (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).restartInput(input)
        }
    }

    /** The editor's text around the caret, its selection and composing
     *  region (-1 for none), for the keyboard's mirror. */
    fun gpuiSyncInput(
        session: Long,
        generation: Int,
        text: String,
        selectionStart: Int,
        selectionEnd: Int,
        composeStart: Int,
        composeEnd: Int,
        textChanged: Boolean
    ) {
        runOnUiThread {
            input?.sync(
                session, generation, text, selectionStart, selectionEnd,
                composeStart, composeEnd, textChanged
            )
        }
    }

    /**
     * The software keyboard's stand-in: an invisible EditText that holds a
     * mirror of the focused field (the text around the caret, the
     * selection, the composing region; see the vendored GPUI's
     * `ime_mirror`), so the keyboard can autocorrect, suggest and resume
     * composing a word, as with a real text field. After each batch of
     * keyboard edits the whole mirror goes back to Rust through
     * [nativeImeState], with the generation of the state it was edited
     * from: Rust turns the difference into edits of the field and drops a
     * report made against a state the editor has since moved on from.
     */
    private inner class InputProxy : EditText(this@MainActivity) {
        private var session: Long = 0
        private var generation: Int = -1
        private var depth: Int = 0
        private var syncing: Boolean = false
        private var connection: InputConnection? = null

        init {
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(
                    s: CharSequence, start: Int, count: Int, after: Int
                ) {}

                override fun onTextChanged(
                    s: CharSequence, start: Int, before: Int, count: Int
                ) {}

                override fun afterTextChanged(text: Editable) {
                    // Edits outside a keyboard batch (a hardware keyboard
                    // typing into the widget) report on their own.
                    if (depth == 0) report()
                }
            })
        }

        override fun onSelectionChanged(selStart: Int, selEnd: Int) {
            super.onSelectionChanged(selStart, selEnd)
            @Suppress("SENSELESS_COMPARISON")
            if (depth == 0 && text != null) report()
        }

        fun reset(nextSession: Long) {
            syncing = true
            text.clear()
            syncing = false
            session = nextSession
            generation = -1
        }

        fun sync(
            forSession: Long,
            nextGeneration: Int,
            mirrored: String,
            selectionStart: Int,
            selectionEnd: Int,
            composeStart: Int,
            composeEnd: Int,
            textChanged: Boolean
        ) {
            if (forSession != session) return
            syncing = true
            generation = nextGeneration
            val editable = text
            if (editable.toString() != mirrored) editable.replace(0, editable.length, mirrored)
            val clamp = { at: Int -> at.coerceIn(0, editable.length) }
            Selection.setSelection(editable, clamp(selectionStart), clamp(selectionEnd))
            BaseInputConnection.removeComposingSpans(editable)
            if (composeStart >= 0) connection?.setComposingRegion(clamp(composeStart), clamp(composeEnd))
            syncing = false
            val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            if (textChanged) {
                imm.restartInput(this)
            } else {
                imm.updateSelection(this, selectionStart, selectionEnd, composeStart, composeEnd)
            }
        }

        private fun report() {
            if (syncing || generation < 0) return
            val editable = text
            nativeImeState(
                session,
                generation,
                editable.toString(),
                maxOf(0, Selection.getSelectionStart(editable)),
                maxOf(0, Selection.getSelectionEnd(editable)),
                BaseInputConnection.getComposingSpanStart(editable),
                BaseInputConnection.getComposingSpanEnd(editable)
            )
        }

        private fun pressEnter() {
            nativeKey(KeyEvent.KEYCODE_ENTER, KeyEvent.ACTION_DOWN, 0)
            nativeKey(KeyEvent.KEYCODE_ENTER, KeyEvent.ACTION_UP, 0)
        }

        private fun endEdit() {
            if (--depth == 0) report()
        }

        // A hardware Enter is the editor's Enter too, not a line feed in
        // the mirror, and a shortcut (Ctrl, Alt or Meta held) is the
        // editor's, not a character for the mirror (Alt+S typed "ß").
        private fun isEditorKey(keyCode: Int, event: KeyEvent): Boolean =
            keyCode == KeyEvent.KEYCODE_ENTER || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER ||
                event.isCtrlPressed || event.isAltPressed || event.isMetaPressed

        override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
            if (!isEditorKey(keyCode, event)) return super.onKeyDown(keyCode, event)
            nativeKey(keyCode, KeyEvent.ACTION_DOWN, event.metaState)
            return true
        }

        override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
            if (!isEditorKey(keyCode, event)) return super.onKeyUp(keyCode, event)
            nativeKey(keyCode, KeyEvent.ACTION_UP, event.metaState)
            return true
        }

        override fun onKeyPreIme(keyCode: Int, event: KeyEvent): Boolean {
            if (keyCode == KeyEvent.KEYCODE_BACK &&
                event.action == KeyEvent.ACTION_UP
            ) {
                // Dismissed with Back: the keyboard is gone, the editor
                // should drop its composition.
                nativeIme(session, 4, "", 0, 0)
            }
            return super.onKeyPreIme(keyCode, event)
        }

        override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
            val base = super.onCreateInputConnection(info) ?: return null
            val connectionSession = session
            // Everything the keyboard does is one batch: whatever it
            // changed is reported once, when the outermost call returns.
            fun <T> batch(edit: () -> T): T {
                depth++
                try {
                    return edit()
                } finally {
                    endEdit()
                }
            }
            val wrapper = object : InputConnectionWrapper(base, false) {
                override fun beginBatchEdit(): Boolean {
                    if (connectionSession != session) return false
                    depth++
                    return super.beginBatchEdit()
                }

                override fun endBatchEdit(): Boolean {
                    if (connectionSession != session) return false
                    val result = super.endBatchEdit()
                    if (depth > 0) endEdit()
                    return result
                }

                override fun setComposingText(text: CharSequence, cursor: Int): Boolean =
                    connectionSession == session && batch { super.setComposingText(text, cursor) }

                override fun setComposingRegion(start: Int, end: Int): Boolean =
                    connectionSession == session && batch { super.setComposingRegion(start, end) }

                override fun finishComposingText(): Boolean =
                    connectionSession == session && batch { super.finishComposingText() }

                override fun commitText(text: CharSequence, cursor: Int): Boolean {
                    if (connectionSession != session) return false
                    // The keyboard's Enter is the editor's Enter key, not a
                    // line feed in the text: a single-line field commits on
                    // it, the Script Editor indents the new line.
                    if (text.toString() == "\n") {
                        pressEnter()
                        return true
                    }
                    return batch { super.commitText(text, cursor) }
                }

                override fun setSelection(start: Int, end: Int): Boolean =
                    connectionSession == session && batch { super.setSelection(start, end) }

                override fun deleteSurroundingText(before: Int, after: Int): Boolean =
                    connectionSession == session &&
                        batch { super.deleteSurroundingText(before, after) }

                override fun deleteSurroundingTextInCodePoints(before: Int, after: Int): Boolean =
                    connectionSession == session &&
                        batch { super.deleteSurroundingTextInCodePoints(before, after) }

                override fun sendKeyEvent(event: KeyEvent): Boolean {
                    if (connectionSession != session) return false
                    val down = event.action == KeyEvent.ACTION_DOWN
                    when (event.keyCode) {
                        KeyEvent.KEYCODE_DEL -> {
                            if (down) batch {
                                val editable = this@InputProxy.text
                                val start = Selection.getSelectionStart(editable)
                                val end = Selection.getSelectionEnd(editable)
                                if (start != end) super.commitText("", 1)
                                else super.deleteSurroundingTextInCodePoints(1, 0)
                            }
                            return true
                        }
                        KeyEvent.KEYCODE_ENTER -> {
                            if (down) pressEnter()
                            return true
                        }
                    }
                    return super.sendKeyEvent(event)
                }

                override fun performEditorAction(action: Int): Boolean {
                    if (connectionSession != session) return false
                    if (action == EditorInfo.IME_ACTION_DONE) {
                        finishComposingText()
                        nativeIme(session, 4, "", 0, 0)
                        return true
                    }
                    pressEnter()
                    return true
                }
            }
            connection = wrapper
            return wrapper
        }
    }

    // ── the native methods (src/bridge.rs) ───────────────────────────────

    private external fun nativeSurfaceCreated(surface: Surface, density: Float)
    private external fun nativeSurfaceChanged(surface: Surface, density: Float)
    private external fun nativeSurfaceDestroyed()
    private external fun nativeMotion(
        action: Int,
        actionIndex: Int,
        ids: IntArray,
        xs: FloatArray,
        ys: FloatArray
    ): Boolean
    private external fun nativeKey(keyCode: Int, action: Int, metaState: Int)
    private external fun nativeIme(
        session: Long,
        kind: Int,
        text: String,
        start: Int,
        end: Int
    )
    private external fun nativeImeState(
        session: Long,
        generation: Int,
        text: String,
        selectionStart: Int,
        selectionEnd: Int,
        composeStart: Int,
        composeEnd: Int
    )
    private external fun nativeThermal(status: Int)
    private external fun nativeLastExit(reason: Int)
    private external fun nativeNetwork(unmetered: Boolean)
    private external fun nativeResumed()
    private external fun nativePaused()

    companion object {
        private const val INSTALL_STATUS = "io.github.chteau.rbxnative.INSTALL_STATUS"

        init {
            // GameActivity loads the library itself in onCreate (from the
            // android.app.lib_name meta-data xbuild writes); loading it here
            // first only makes the native methods of THIS class resolve
            // should any be reached before that.
            System.loadLibrary("rbx_android")
        }

        // The Android clipboard, for the platform layer's JNI bridge (the
        // same contract as GpuiPathPicker.openFiles: a static taking the
        // activity, called from Rust). The system clipboard only allows
        // this app to READ it while it is focused, which is when a paste
        // happens anyway.
        @JvmStatic
        fun readClipboardText(activity: Activity): String? {
            val clipboard =
                activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                ?: return null
            val clip = clipboard.primaryClip ?: return null
            if (clip.itemCount == 0) return null
            val text = clip.getItemAt(0)?.coerceToText(activity) ?: return null
            return text.toString()
        }

        @JvmStatic
        fun writeClipboardText(activity: Activity, text: String) {
            val clipboard =
                activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                ?: return
            clipboard.setPrimaryClip(ClipData.newPlainText("rbxstudio", text))
        }
    }
}
