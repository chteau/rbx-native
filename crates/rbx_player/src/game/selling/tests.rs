use std::time::Duration;

use rbx_lua::server::Services;

use super::super::session;
use super::*;

const PLAYER: i64 = -1;

/// A shop that sells a hundred coins and a pass, and says what it hears.
const SHOP: &str = "
local market = game:GetService('MarketplaceService')
local coins = game:GetService('DataStoreService'):GetDataStore('Coins')
market.ProcessReceipt = function(receipt)
    print('receipt', receipt.ProductId, receipt.PurchaseId)
    coins:IncrementAsync(tostring(receipt.PlayerId), 100)
    return Enum.ProductPurchaseDecision.PurchaseGranted
end
market.PromptProductPurchaseFinished:Connect(function(user, id, bought) print('closed', id, bought) end)
market.PromptGamePassPurchaseFinished:Connect(function(p, id, bought) print('pass', id, bought) end)
game.Players.PlayerAdded:Connect(function(player)
    print('coins', coins:GetAsync(tostring(player.UserId)) or 0)
    task.wait(0.5)
    print('owns', market:UserOwnsGamePassAsync(player.UserId, 22))
    local info = market:GetProductInfo(11, Enum.InfoType.Product)
    print('costs', info.Name, info.StorePrice, info.PriceInRobux)
    print('unknown', pcall(market.GetProductInfo, market, 999, Enum.InfoType.Product))
    market:PromptProductPurchase(player, 999)
    task.wait(0.2)
    market:PromptProductPurchase(player, 11)
    task.wait(0.5)
    market:PromptGamePassPurchase(player, 22)
    task.wait(0.5)
    print('owns after', market:UserOwnsGamePassAsync(player.UserId, 22))
    print('now', coins:GetAsync(tostring(player.UserId)))
    print('done')
end)";

const LIST: &str = "
[[product]]
product = 11
name = \"Coins\"
price = \"0,99 EUR\"

[[product]]
game_pass = 22
";

/// One start of the game, until its script is done; gives what it printed.
fn play(folder: &Path, answer: &str) -> Vec<String> {
    let mut place = rbx_sim::conformance::bare_place();
    let mut services = place.root_refs().iter().copied();
    let scripts = services.find(|&s| place.get(s).unwrap().class() == "ServerScriptService");
    let script = place.new_instance("Script", "Shop", scripts);
    place
        .set_property(script, "Source", Variant::String(SHOP.into()))
        .unwrap();

    let setup = Setup {
        shop: Shop {
            products: Products::read(LIST).unwrap(),
            test: true,
        },
        ..Setup::default()
    };
    let mut selling = Selling::new(&setup, "Game", Some(folder), Mode::Solo);
    let mut session = session(
        place,
        Services {
            data_file: Some(folder.join("saves.json")),
            universe: Some(folder.display().to_string()),
            shop: Some(selling.front()),
            ..Services::default()
        },
    )
    .unwrap();
    session.start();
    session.join_later("Player", PLAYER, None);
    let mut world = World::Here(Box::new(session));
    let mut lines = Vec::new();
    let mut joined = false;
    let started = Instant::now();
    while !lines.iter().any(|line: &String| line.contains("done")) {
        assert!(started.elapsed() < Duration::from_secs(60), "{lines:#?}");
        world.step();
        if !joined && world.ready() {
            joined = true;
            selling.joined();
        }
        lines.extend(world.take_output());
        selling.step(&mut world, PLAYER, joined, &mut lines);
        if !selling.state(0.)["shop"]["dialog"].is_null() {
            selling.asked(Ask::Answer(answer.into()));
        }
    }
    assert_eq!(selling.state(0.)["missing"], 1);
    world.shutdown();
    lines
}

fn count(lines: &[String], what: &str) -> usize {
    lines.iter().filter(|line| line.contains(what)).count()
}

#[test]
fn a_script_sells_through_the_store_and_nothing_is_given_twice() {
    let folder = tempfile::tempdir().unwrap();
    let lines = play(folder.path(), "buy");
    for line in [
        "coins 0",
        "owns false",
        "costs Coins 0,99 EUR 0",
        "unknown false",
        "closed 999 false",
        "Product 999 is not available here",
        "receipt 11 test-1",
        "closed 11 true",
        "pass 22 true",
        "owns after true",
        "now 100",
    ] {
        assert_eq!(count(&lines, line), 1, "{line}: {lines:#?}");
    }

    // Again, with everything the first run kept and a player who says no.
    let lines = play(folder.path(), "cancel");
    for line in ["coins 100", "owns true", "closed 11 false", "now 100"] {
        assert_eq!(count(&lines, line), 1, "{line}: {lines:#?}");
    }
    assert_eq!(count(&lines, "receipt"), 0, "{lines:#?}");
}

#[test]
fn a_friends_game_sells_nothing() {
    let setup = Setup {
        shop: Shop {
            products: Products::read(LIST).unwrap(),
            test: true,
        },
        ..Setup::default()
    };
    let selling = Selling::new(&setup, "Game", None, Mode::Friends);
    assert!(selling.state(0.).is_null());
    assert!(selling.front().find("product:11").is_none());
}
