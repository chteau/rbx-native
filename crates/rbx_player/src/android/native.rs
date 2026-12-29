//! The way to the app's own Java, `PlayerActivity` (`android/` beside
//! `src/`). An app that sells nothing and shows no ads runs on Android's own
//! `NativeActivity` instead, which has none of these methods.

use jni::objects::{JString, JValue};

use super::activity;
use crate::native::Native;
use crate::shop::products::Side;

/// What the activity can do, or `None` when it is Android's own.
pub(crate) fn native() -> Option<Native> {
    let parts = call("rbxParts")?;
    let has = |part: &str| parts.split(',').any(|one| one == part);
    Some(Native {
        side: Side::Google,
        ask,
        next,
        shop: has("shop"),
        ads: has("ads"),
    })
}

fn ask(text: &str) {
    activity(|env, activity| {
        let text = env.new_string(text)?;
        let signature = "(Ljava/lang/String;)V";
        env.call_method(activity, "rbxAsk", signature, &[JValue::Object(&text)])?;
        Ok(Some(()))
    });
}

fn next() -> Option<String> {
    call("rbxNext")
}

/// Calls a method that takes nothing and gives a text, or null.
fn call(method: &str) -> Option<String> {
    activity(|env, activity| {
        let text = env.call_method(activity, method, "()Ljava/lang/String;", &[])?;
        let text = text.l()?;
        if text.is_null() {
            return Ok(None);
        }
        let text = JString::from(text);
        let text: String = env.get_string(&text)?.into();
        Ok(Some(text))
    })
}
