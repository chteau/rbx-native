package com.rbxnative.player;

import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ConcurrentLinkedQueue;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * The game's only screen. All of the game is in the native library; here is
 * the way to what Android only has in Java. The three methods that start
 * with rbx are called from Rust (src/android/native.rs), on the game's own
 * thread. What is said over them is in src/shop/bridge.rs and src/ads.rs.
 */
public final class PlayerActivity extends NativeActivity {
    private final ConcurrentLinkedQueue<String> said = new ConcurrentLinkedQueue<>();
    private List<Part> parts = List.of();

    @Override
    protected void onCreate(Bundle state) {
        // Before the library starts asking.
        parts = Parts.of(this);
        super.onCreate(state);
    }

    /** The parts in this app, with commas between. */
    public String rbxParts() {
        List<String> names = new ArrayList<>();
        for (Part part : parts) {
            names.add(part.name());
        }
        return String.join(",", names);
    }

    /** Asks for something. It never waits: the answer comes by rbxNext. */
    public void rbxAsk(String text) {
        runOnUiThread(() -> {
            try {
                JSONObject asked = new JSONObject(text);
                String what = asked.getString("do");
                if (what.equals("open")) {
                    open(asked.getString("url"));
                    return;
                }
                for (Part part : parts) {
                    if (part.ask(what, asked)) {
                        return;
                    }
                }
            } catch (JSONException wrong) {
                // The library and this are always of one version.
                throw new IllegalArgumentException(wrong);
            }
        });
    }

    /** The next thing there is to say, or null. */
    public String rbxNext() {
        return said.poll();
    }

    /** Says something, for whoever is called {@code to} on the other side. */
    void say(String to, String what, Object... more) {
        said.add(json(more, "to", to, "say", what).toString());
    }

    /** An object of names and values that follow each other. */
    static JSONObject json(Object[] more, Object... first) {
        JSONObject out = new JSONObject();
        try {
            for (Object[] row : new Object[][] {first, more}) {
                for (int at = 0; at < row.length; at += 2) {
                    out.put((String) row[at], row[at + 1]);
                }
            }
        } catch (JSONException wrong) {
            // Only for numbers that aren't any.
            throw new IllegalArgumentException(wrong);
        }
        return out;
    }

    private void open(String url) {
        Uri address = Uri.parse(url);
        boolean mail = "mailto".equals(address.getScheme());
        if (!mail && !"https".equals(address.getScheme())) {
            return;
        }
        Intent intent = new Intent(mail ? Intent.ACTION_SENDTO : Intent.ACTION_VIEW, address);
        try {
            startActivity(intent);
        } catch (ActivityNotFoundException none) {
            // No mail app and no browser: nothing to open it with.
        }
    }
}
