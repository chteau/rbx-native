package com.rbxnative.player;

import java.util.List;

/** The store and the ads. */
final class Parts {
    private Parts() {}

    static List<Part> of(PlayerActivity activity) {
        return List.of(new Shop(activity), new Ads(activity));
    }
}
