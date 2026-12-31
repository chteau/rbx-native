package com.rbxnative.player;

import com.android.billingclient.api.AcknowledgePurchaseParams;
import com.android.billingclient.api.BillingClient;
import com.android.billingclient.api.BillingClient.BillingResponseCode;
import com.android.billingclient.api.BillingClient.ProductType;
import com.android.billingclient.api.BillingClientStateListener;
import com.android.billingclient.api.BillingFlowParams;
import com.android.billingclient.api.BillingFlowParams.ProductDetailsParams;
import com.android.billingclient.api.BillingResult;
import com.android.billingclient.api.ConsumeParams;
import com.android.billingclient.api.PendingPurchasesParams;
import com.android.billingclient.api.ProductDetails;
import com.android.billingclient.api.ProductDetails.OneTimePurchaseOfferDetails;
import com.android.billingclient.api.ProductDetails.PricingPhase;
import com.android.billingclient.api.ProductDetails.SubscriptionOfferDetails;
import com.android.billingclient.api.Purchase;
import com.android.billingclient.api.QueryProductDetailsParams;
import com.android.billingclient.api.QueryPurchasesParams;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Google Play's store. It decides nothing: what was paid for goes to the
 * game's own side, which writes it down, gives it, and only then has it
 * finished here. See
 * https://developer.android.com/google/play/billing/integrate.
 */
final class Shop implements Part {
    private static final String CONSUMABLE = "consumable";
    private static final String SUBSCRIPTION = "subscription";

    /** Something that needs the store: whether it can be reached. */
    private interface Then {
        void go(boolean there, String why);
    }

    private final PlayerActivity activity;
    private final BillingClient store;
    private final List<Then> waiting = new ArrayList<>();
    private boolean connecting;

    /** By product id. */
    private final Map<String, String> kinds = new HashMap<>();

    private final Map<String, String> plans = new HashMap<>();
    private final Map<String, ProductDetails> details = new HashMap<>();
    /** Purchases being finished, by token: what the game calls them. */
    private final Map<String, String> finishing = new HashMap<>();
    /** The product the store's window is open for. */
    private String buying;

    Shop(PlayerActivity activity) {
        this.activity = activity;
        store =
                BillingClient.newBuilder(activity)
                        .setListener(this::updated)
                        .enablePendingPurchases(
                                PendingPurchasesParams.newBuilder()
                                        .enableOneTimeProducts()
                                        .build())
                        .enableAutoServiceReconnection()
                        .build();
    }

    @Override
    public String name() {
        return "shop";
    }

    @Override
    public boolean ask(String what, JSONObject asked) throws JSONException {
        switch (what) {
            case "list":
                list(asked.getJSONArray("products"));
                return true;
            case "buy":
                buy(asked.getString("id"));
                return true;
            case "finish":
                finish(
                        asked.getString("id"),
                        asked.getString("proof"),
                        asked.getString("kind").equals(CONSUMABLE));
                return true;
            case "look":
            case "restore":
                connected(this::look);
                return true;
            default:
                return false;
        }
    }

    private void say(String what, Object... more) {
        activity.say("shop", what, more);
    }

    private static boolean ok(BillingResult result) {
        return result.getResponseCode() == BillingResponseCode.OK;
    }

    private static String why(BillingResult result) {
        return result.getResponseCode() + " " + result.getDebugMessage();
    }

    private void connected(Then then) {
        if (store.isReady()) {
            then.go(true, "");
            return;
        }
        waiting.add(then);
        if (connecting) {
            return;
        }
        connecting = true;
        store.startConnection(
                new BillingClientStateListener() {
                    @Override
                    public void onBillingSetupFinished(BillingResult result) {
                        activity.runOnUiThread(() -> settled(ok(result), why(result)));
                    }

                    @Override
                    public void onBillingServiceDisconnected() {
                        activity.runOnUiThread(() -> settled(false, "disconnected"));
                    }
                });
    }

    private void settled(boolean there, String why) {
        connecting = false;
        List<Then> now = new ArrayList<>(waiting);
        waiting.clear();
        for (Then then : now) {
            then.go(there, why);
        }
    }

    // What there is --------------------------------------------------------

    private void list(JSONArray products) throws JSONException {
        List<QueryProductDetailsParams.Product> once = new ArrayList<>();
        List<QueryProductDetailsParams.Product> monthly = new ArrayList<>();
        for (int at = 0; at < products.length(); at++) {
            JSONObject row = products.getJSONObject(at);
            String id = row.getString("id");
            String kind = row.getString("kind");
            boolean subscription = kind.equals(SUBSCRIPTION);
            kinds.put(id, kind);
            if (!row.isNull("plan")) {
                plans.put(id, row.getString("plan"));
            }
            (subscription ? monthly : once)
                    .add(
                            QueryProductDetailsParams.Product.newBuilder()
                                    .setProductId(id)
                                    .setProductType(
                                            subscription ? ProductType.SUBS : ProductType.INAPP)
                                    .build());
        }
        connected(
                (there, why) -> {
                    if (!there) {
                        say("trouble", "asked", "list", "why", why);
                        return;
                    }
                    // The store takes one kind at a time.
                    JSONArray goods = new JSONArray();
                    query(once, goods, () -> query(monthly, goods, () -> say("listed", "goods", goods)));
                });
    }

    private void query(
            List<QueryProductDetailsParams.Product> products, JSONArray goods, Runnable then) {
        if (products.isEmpty()) {
            then.run();
            return;
        }
        store.queryProductDetailsAsync(
                QueryProductDetailsParams.newBuilder().setProductList(products).build(),
                (result, found) ->
                        activity.runOnUiThread(
                                () -> {
                                    if (!ok(result)) {
                                        say("trouble", "asked", "list", "why", why(result));
                                        return;
                                    }
                                    for (ProductDetails one : found.getProductDetailsList()) {
                                        details.put(one.getProductId(), one);
                                        JSONObject row = row(one);
                                        if (row != null) {
                                            goods.put(row);
                                        }
                                    }
                                    then.run();
                                }));
    }

    /** What is said of a product, or null when nobody here can buy it. */
    private JSONObject row(ProductDetails one) {
        String price;
        String currency;
        long micros;
        if (one.getProductType().equals(ProductType.SUBS)) {
            SubscriptionOfferDetails offer = plan(one);
            if (offer == null) {
                return null;
            }
            // The last one is what is paid in the end, after any trial.
            List<PricingPhase> phases = offer.getPricingPhases().getPricingPhaseList();
            PricingPhase phase = phases.get(phases.size() - 1);
            price = phase.getFormattedPrice();
            currency = phase.getPriceCurrencyCode();
            micros = phase.getPriceAmountMicros();
        } else {
            OneTimePurchaseOfferDetails offer = one.getOneTimePurchaseOfferDetails();
            if (offer == null) {
                return null;
            }
            price = offer.getFormattedPrice();
            currency = offer.getPriceCurrencyCode();
            micros = offer.getPriceAmountMicros();
        }
        return PlayerActivity.json(
                new Object[0],
                "id", one.getProductId(),
                "name", one.getName(),
                "description", one.getDescription(),
                "price", price,
                "currency", currency,
                "amount", micros / 1e6);
    }

    /** The developer's base plan at its plain price, or the first there is. */
    private SubscriptionOfferDetails plan(ProductDetails one) {
        List<SubscriptionOfferDetails> offers = one.getSubscriptionOfferDetails();
        if (offers == null) {
            return null;
        }
        String wanted = plans.get(one.getProductId());
        for (SubscriptionOfferDetails offer : offers) {
            boolean right = wanted == null || wanted.equals(offer.getBasePlanId());
            if (right && offer.getOfferId() == null) {
                return offer;
            }
        }
        return null;
    }

    // Buying ---------------------------------------------------------------

    private void buy(String id) {
        ProductDetails one = details.get(id);
        if (one == null) {
            failed("the store doesn't have " + id);
            return;
        }
        String token = null;
        if (one.getProductType().equals(ProductType.SUBS)) {
            SubscriptionOfferDetails offer = plan(one);
            token = offer == null ? null : offer.getOfferToken();
        } else if (one.getOneTimePurchaseOfferDetails() != null) {
            token = one.getOneTimePurchaseOfferDetails().getOfferToken();
        }
        ProductDetailsParams.Builder product =
                ProductDetailsParams.newBuilder().setProductDetails(one);
        // An empty one is an error to the library, none at all is not.
        if (token != null && !token.isEmpty()) {
            product.setOfferToken(token);
        }
        buying = id;
        BillingResult result =
                store.launchBillingFlow(
                        activity,
                        BillingFlowParams.newBuilder()
                                .setProductDetailsParamsList(List.of(product.build()))
                                .build());
        if (!ok(result)) {
            failed(why(result));
        }
    }

    private void failed(String why) {
        buying = null;
        say("closed", "how", "failed", "why", why);
    }

    /** The store's window closed, or something was paid without one. */
    private void updated(BillingResult result, List<Purchase> purchases) {
        activity.runOnUiThread(
                () -> {
                    int code = result.getResponseCode();
                    if (code == BillingResponseCode.USER_CANCELED) {
                        buying = null;
                        say("closed", "how", "cancelled");
                    } else if (!ok(result) || purchases == null) {
                        failed(why(result));
                    } else {
                        for (Purchase purchase : purchases) {
                            paid(purchase);
                        }
                        if (buying != null) {
                            // Paid for something else meanwhile.
                            buying = null;
                            say("closed", "how", "cancelled");
                        }
                    }
                });
    }

    private void paid(Purchase purchase) {
        boolean waits = purchase.getPurchaseState() != Purchase.PurchaseState.PURCHASED;
        for (JSONObject row : rows(purchase)) {
            if (row.optString("product").equals(buying)) {
                buying = null;
                say("closed", "how", waits ? "waiting" : "paid", "purchase", row);
            } else if (!waits) {
                say("paid", "purchase", row);
            }
        }
    }

    /** One for each product in it, which is one as long as nobody sells sets. */
    private List<JSONObject> rows(Purchase purchase) {
        List<JSONObject> rows = new ArrayList<>();
        for (Purchase.Product product : purchase.getProductsList()) {
            String id = product.getProductId();
            // One that is bought again is finished by using it up.
            boolean finished = purchase.isAcknowledged() && !CONSUMABLE.equals(kinds.get(id));
            rows.add(
                    PlayerActivity.json(
                            new Object[0],
                            "product", id,
                            "id", "",
                            "proof", purchase.getPurchaseToken(),
                            "waiting",
                                    purchase.getPurchaseState() != Purchase.PurchaseState.PURCHASED,
                            "finished", finished));
        }
        return rows;
    }

    // What the player has --------------------------------------------------

    private void look(boolean there, String why) {
        if (!there) {
            say("trouble", "asked", "look", "why", why);
            return;
        }
        JSONArray all = new JSONArray();
        purchases(ProductType.INAPP, all, () ->
                purchases(ProductType.SUBS, all, () -> say("has", "purchases", all)));
    }

    private void purchases(String type, JSONArray all, Runnable then) {
        store.queryPurchasesAsync(
                QueryPurchasesParams.newBuilder().setProductType(type).build(),
                (result, purchases) ->
                        activity.runOnUiThread(
                                () -> {
                                    if (!ok(result)) {
                                        say("trouble", "asked", "look", "why", why(result));
                                        return;
                                    }
                                    for (Purchase purchase : purchases) {
                                        seen(purchase, all);
                                    }
                                    then.run();
                                }));
    }

    private void seen(Purchase purchase, JSONArray all) {
        // Not paid any more: Google shows its own message about it.
        if (purchase.isSuspended()) {
            return;
        }
        // The game's server told Google first.
        String id = purchase.isAcknowledged() ? finishing.get(purchase.getPurchaseToken()) : null;
        for (JSONObject row : rows(purchase)) {
            all.put(row);
            if (id != null && row.optBoolean("finished")) {
                finishing.remove(purchase.getPurchaseToken());
                say("finished", "id", id);
            }
        }
    }

    /**
     * The player has it. Within three days of the payment Google wants to
     * hear so, or it gives the money back.
     */
    private void finish(String id, String token, boolean used) {
        finishing.put(token, id);
        connected(
                (there, why) -> {
                    if (!there) {
                        say("trouble", "asked", "finish", "why", why);
                    } else if (used) {
                        store.consumeAsync(
                                ConsumeParams.newBuilder().setPurchaseToken(token).build(),
                                (result, same) -> finished(result, token, id));
                    } else {
                        store.acknowledgePurchase(
                                AcknowledgePurchaseParams.newBuilder()
                                        .setPurchaseToken(token)
                                        .build(),
                                result -> finished(result, token, id));
                    }
                });
    }

    private void finished(BillingResult result, String token, String id) {
        activity.runOnUiThread(
                () -> {
                    // Not owned any more: it was used up before.
                    boolean gone = result.getResponseCode() == BillingResponseCode.ITEM_NOT_OWNED;
                    if (ok(result) || gone) {
                        finishing.remove(token);
                        say("finished", "id", id);
                    } else {
                        say("trouble", "asked", "finish", "why", why(result));
                        connected(this::look);
                    }
                });
    }
}
