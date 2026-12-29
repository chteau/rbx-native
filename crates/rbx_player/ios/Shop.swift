// The App Store, by StoreKit 2. It decides nothing: what was paid for goes to
// the game's own side, which writes it down, gives it, and only then has it
// finished here. See
// https://developer.apple.com/documentation/storekit/in-app-purchase.

import Foundation
import StoreKit
import UIKit

@MainActor
final class Shop {
    static let shared = Shop()

    private var products: [String: Product] = [:]
    private var listening: Task<Void, Never>?

    /// Purchases that come without the store's window: one a parent allowed,
    /// one made on another phone, one from before the app was closed.
    func listen() {
        guard listening == nil else { return }
        listening = Task {
            for await result in Transaction.updates {
                guard case .verified(let paid) = result else { continue }
                if paid.revocationDate != nil {
                    // Given back: what the player still has is said anew.
                    await look()
                } else {
                    say("paid", ["purchase": row(result, paid, finished: false)])
                }
            }
        }
    }

    /// Whether `what` was the store's to do.
    func ask(_ what: String, _ asked: [String: Any]) -> Bool {
        switch what {
        case "list":
            let rows = asked["products"] as? [[String: Any]] ?? []
            let ids = rows.compactMap { $0["id"] as? String }
            Task { await list(ids) }
        case "buy":
            let id = asked["id"] as? String ?? ""
            Task { await buy(id) }
        case "finish":
            let id = asked["id"] as? String ?? ""
            Task { await finish(id) }
        case "look":
            Task { await look() }
        case "restore":
            Task { await restore() }
        default:
            return false
        }
        return true
    }

    private func say(_ what: String, _ more: [String: Any] = [:]) {
        Said.shared.add(to: "shop", say: what, more)
    }

    private func trouble(_ asked: String, _ error: Error) {
        say("trouble", ["asked": asked, "why": error.localizedDescription])
    }

    private func row(
        _ result: VerificationResult<Transaction>, _ paid: Transaction, finished: Bool
    ) -> [String: Any] {
        [
            "product": paid.productID,
            "id": String(paid.id),
            "proof": result.jwsRepresentation,
            "waiting": false,
            "finished": finished,
        ]
    }

    private func list(_ ids: [String]) async {
        do {
            let found = try await Product.products(for: ids)
            for product in found {
                products[product.id] = product
            }
            let goods: [[String: Any]] = found.map { product in
                [
                    "id": product.id,
                    "name": product.displayName,
                    "description": product.description,
                    "price": product.displayPrice,
                    "currency": product.priceFormatStyle.currencyCode,
                    "amount": NSDecimalNumber(decimal: product.price).doubleValue,
                ]
            }
            say("listed", ["goods": goods])
        } catch {
            trouble("list", error)
        }
    }

    private func purchase(_ product: Product) async throws -> Product.PurchaseResult {
        if #available(iOS 17.0, *), let scene = gameScene() {
            return try await product.purchase(confirmIn: scene)
        }
        return try await product.purchase()
    }

    private func buy(_ id: String) async {
        guard let product = products[id] else {
            say("closed", ["how": "failed", "why": "the store doesn't have \(id)"])
            return
        }
        do {
            switch try await purchase(product) {
            case .success(let result):
                switch result {
                case .verified(let paid):
                    let purchase = row(result, paid, finished: false)
                    say("closed", ["how": "paid", "purchase": purchase])
                case .unverified(_, let why):
                    say("closed", ["how": "failed", "why": why.localizedDescription])
                }
            case .pending:
                say("closed", ["how": "waiting"])
            case .userCancelled:
                say("closed", ["how": "cancelled"])
            @unknown default:
                say("closed", ["how": "failed", "why": "an answer nobody knows"])
            }
        } catch {
            say("closed", ["how": "failed", "why": error.localizedDescription])
        }
    }

    /// The game has it on its disk: Apple needn't tell of it again.
    private func finish(_ id: String) async {
        for await result in Transaction.unfinished {
            if case .verified(let paid) = result, String(paid.id) == id {
                await paid.finish()
            }
        }
        // One that isn't there was finished before.
        say("finished", ["id": id])
    }

    /// Everything the player has, and what was paid and not given yet.
    private func look() async {
        var rows: [String: [String: Any]] = [:]
        for await result in Transaction.currentEntitlements {
            if case .verified(let paid) = result {
                rows[String(paid.id)] = row(result, paid, finished: true)
            }
        }
        for await result in Transaction.unfinished {
            if case .verified(let paid) = result, paid.revocationDate == nil {
                rows[String(paid.id)] = row(result, paid, finished: false)
            }
        }
        say("has", ["purchases": Array(rows.values)])
    }

    /// Asks Apple itself, which may ask the player for their password: only
    /// ever because they pressed the button.
    private func restore() async {
        do {
            try await AppStore.sync()
            await look()
        } catch {
            trouble("look", error)
        }
    }
}
