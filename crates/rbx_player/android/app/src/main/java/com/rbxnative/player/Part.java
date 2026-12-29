package com.rbxnative.player;

import org.json.JSONException;
import org.json.JSONObject;

/** Something of the phone's the game can ask for: its store, its ads. */
interface Part {
    /** What it is called in {@link PlayerActivity#rbxParts}. */
    String name();

    /**
     * Does what {@code asked} says, if it is this part's to do. On the main
     * thread; it must not wait for anything.
     */
    boolean ask(String what, JSONObject asked) throws JSONException;
}
