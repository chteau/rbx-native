---
title: "Test purchases"
description: "Buy passes, products and items in a test without spending Robux."
area: "play"
order: 20
---

During Play, game passes, developer products, catalog items, bundles and subscriptions can be bought for free. Your game code doesn't change. {.lead}

## How it works

- Play has the dialog built in. Legacy Play swaps the published copy's `MarketplaceService` lookups for a stand-in.
- Prompts open a copy of Roblox's test purchase dialog, same motion, backdrop and Buy delay, then "Purchase completed".
- A bought pass, item, bundle or subscription stays owned for the rest of the session.
- Developer products go through your `ProcessReceipt` (or `BindReceiptHandler`) like for real.

More in the docs: [Playtesting](/docs/playtesting/). {.see}
