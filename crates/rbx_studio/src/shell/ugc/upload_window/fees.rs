//! The Fees card: what this upload costs and what the Creator Hub step will.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_ugc::spec;

use super::super::ItemKind;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

const FEES_PAGE: &str =
    "https://create.roblox.com/docs/marketplace/marketplace-fees-and-commissions";

/// `n` with comma thousands separators.
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn upload_fee(emissive: bool) -> u32 {
    if emissive {
        spec::EMISSIVE_UPLOAD_FEE
    } else {
        spec::UPLOAD_FEE
    }
}

fn advance(kind: ItemKind, emissive: bool) -> String {
    match spec::publishing_advance(kind.asset) {
        Some((plain, limited)) => {
            let plain = if emissive {
                plain * spec::EMISSIVE_ADVANCE_FACTOR
            } else {
                plain
            };
            t!(
                "ugc6-fees-advance",
                plain = thousands(plain),
                limited = thousands(limited)
            )
        }
        None => t!("ugc6-fees-no-advance", asset = kind.asset.label()),
    }
}

fn row(title: &'static str, detail: String, amount: String) -> Div {
    h_flex()
        .items_start()
        .gap(px(12.))
        .py(px(8.))
        .border_b_1()
        .border_color(tokens::border())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    ui::text(13., 18.)
                        .text_color(tokens::text_strong())
                        .child(title),
                )
                .child(ui::text(12., 16.).text_color(tokens::text2()).child(detail)),
        )
        .child(
            ui::text(13., 18.)
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tokens::text_strong())
                .text_right()
                .child(amount),
        )
}

pub(super) fn fees_view(kind: ItemKind, emissive: Option<bool>) -> AnyElement {
    let is_emissive = emissive.unwrap_or(false);
    let hub_detail = match emissive {
        Some(true) => t!("ugc6-fees-hub-emissive"),
        Some(false) => t!("ugc6-fees-hub-plain"),
        None => t!("ugc6-fees-hub-unknown"),
    };
    v_flex()
        .gap(px(12.))
        .child(
            v_flex()
                .child(row(
                    t!("ugc6-fees-native"),
                    t!("ugc6-fees-native-detail").to_string(),
                    t!("ugc6-fees-free").to_string(),
                ))
                .child(row(
                    t!("ugc6-fees-hub"),
                    hub_detail.to_string(),
                    format!("{} Robux", thousands(upload_fee(is_emissive))),
                ))
                .child(row(
                    t!("ugc6-fees-publishing"),
                    t!("ugc6-fees-publishing-detail").to_string(),
                    advance(kind, is_emissive),
                )),
        )
        .child(
            v_flex()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(8.))
                .bg(ui::wash())
                .child(
                    ui::text(12.5, 18.)
                        .text_color(tokens::text())
                        .child(t!("ugc6-fees-no-api")),
                )
                .child(
                    ui::text(12.5, 18.)
                        .text_color(tokens::text2())
                        .child(t!("ugc6-fees-unconfirmed")),
                )
                .child(
                    h_flex().child(
                        ui::external_button(
                            "ugc-upload-fees-link",
                            t!("ugc6-fees-link"),
                            Weight::Ghost,
                            true,
                        )
                        .on_click(|_, _, cx| cx.open_url(FEES_PAGE)),
                    ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::thousands;

    #[test]
    fn thousands_are_separated_by_commas() {
        assert_eq!(thousands(80), "80");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
