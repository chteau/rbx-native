//! The Movement tab: Collision, Animation Packs, Animation Clips and
//! Abilities.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_dom::Variant;

use crate::avatar_settings::{
    Rule, Rules, CLIPS_MODE, COLLIDER_SIZE, COLLISION_MODE, CONTROLLER_MODE, HIT_DETECTION,
    PACKS_MODE,
};
use crate::tokens;

use super::super::Shell;
use super::body::slot_mode;
use super::fields::{Field, Group};
use super::widgets::{
    check_row, field, fields_row, label, note, section, segmented, slot_rows, tick,
};

/// The abilities Studio lists, as `AvatarAbilityRules` names them. The
/// class also has `EnableHolding` and `EnableReaching`, which the dock
/// doesn't show.
const ABILITIES: [(&str, &str); 10] = [
    ("EnableClimbing", key!("avatardock-ability-climbing")),
    ("EnableCrouching", key!("avatardock-ability-crouching")),
    ("EnableFallingDown", key!("avatardock-ability-falling-down")),
    ("EnableGettingUp", key!("avatardock-ability-getting-up")),
    ("EnableJumping", key!("avatardock-ability-jumping")),
    ("EnableRunning", key!("avatardock-ability-running")),
    ("EnableSitting", key!("avatardock-ability-sitting")),
    ("EnableSprinting", key!("avatardock-ability-sprinting")),
    ("EnableSwimming", key!("avatardock-ability-swimming")),
    ("EnableTurning", key!("avatardock-ability-turning")),
];

/// `HitAndTouchDetectionMode`, as two radio rows.
const HIT_MODES: [(u32, &str, &str); 2] = [
    (
        0,
        key!("avatardock-hit-parts"),
        key!("avatardock-hit-parts-describe"),
    ),
    (
        1,
        key!("avatardock-hit-collider"),
        key!("avatardock-hit-collider-describe"),
    ),
];

impl Shell {
    pub(super) fn avatar_movement(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rules = Rules::find(&self.dom);
        let dom = &self.dom;
        let Some(fields) = &self.avatar.fields else {
            return Vec::new();
        };

        let mut collision = vec![segmented(
            "avatar-collision",
            &[
                (
                    0,
                    t!("avatardock-collision-default"),
                    t!("avatardock-collision-default-describe"),
                ),
                (
                    1,
                    t!("avatardock-collision-single"),
                    t!("avatardock-collision-single-describe"),
                ),
                (
                    2,
                    t!("avatardock-collision-legacy"),
                    t!("avatardock-collision-legacy-describe"),
                ),
            ],
            rules.enum_of(dom, COLLISION_MODE),
            cx,
            |value| vec![(COLLISION_MODE, Variant::Enum(value))],
        )];
        if rules.enum_of(dom, COLLISION_MODE) == 1 {
            let parts = (0..3)
                .map(|axis| field(fields.input(Field::Axis(COLLIDER_SIZE, axis)), 56., "", cx))
                .collect();
            collision.push(label(t!("avatardock-size")).into_any_element());
            collision.push(fields_row(parts, "", t!("avatardock-studs")).into_any_element());
            collision.push(label(t!("avatardock-hit-detection")).into_any_element());
            let current = rules.enum_of(dom, HIT_DETECTION);
            collision.extend(HIT_MODES.into_iter().map(|(value, text, sentence)| {
                h_flex()
                    .id(SharedString::from(format!("avatar-hit-{value}")))
                    .gap(px(8.))
                    .items_start()
                    .cursor_pointer()
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.apply_avatar_writes(vec![(HIT_DETECTION, Variant::Enum(value))], cx)
                    }))
                    .child(radio(value == current))
                    .child(
                        v_flex()
                            .child(label(crate::i18n::text(text)))
                            .child(note(crate::i18n::text(sentence))),
                    )
                    .into_any_element()
            }));
        }

        let packs = vec![segmented(
            "avatar-packs",
            &[
                (
                    0,
                    t!("avatardock-player-choice"),
                    t!("avatardock-packs-player-describe"),
                ),
                (
                    1,
                    t!("avatardock-packs-r15"),
                    t!("avatardock-packs-r15-describe"),
                ),
                (
                    2,
                    t!("avatardock-packs-r6"),
                    t!("avatardock-packs-r6-describe"),
                ),
            ],
            rules.enum_of(dom, PACKS_MODE),
            cx,
            |value| vec![(PACKS_MODE, Variant::Enum(value))],
        )];

        let mut clips = vec![segmented(
            "avatar-clips",
            &[
                (
                    0,
                    t!("avatardock-player-choice"),
                    t!("avatardock-clips-player-describe"),
                ),
                (
                    1,
                    t!("avatardock-clips-custom"),
                    t!("avatardock-clips-custom-describe"),
                ),
            ],
            self.avatar_slot_mode(CLIPS_MODE, Group::Clip),
            cx,
            |value| slot_mode(CLIPS_MODE, Group::Clip, value),
        )];
        if self.avatar_slot_mode(CLIPS_MODE, Group::Clip) == 1 {
            clips.extend(slot_rows(self, Group::Clip, cx));
        }

        let mut abilities = vec![segmented(
            "avatar-abilities",
            &[
                (
                    0,
                    t!("avatardock-controller-legacy"),
                    t!("avatardock-controller-legacy-describe"),
                ),
                (
                    1,
                    t!("avatardock-controller-library"),
                    t!("avatardock-controller-library-describe"),
                ),
            ],
            rules.enum_of(dom, CONTROLLER_MODE),
            cx,
            |value| vec![(CONTROLLER_MODE, Variant::Enum(value))],
        )];
        if rules.enum_of(dom, CONTROLLER_MODE) == 1 {
            abilities.extend(ABILITIES.into_iter().map(|(name, text)| {
                let key = (Rule::Ability, name);
                let on = rules.bool_of(dom, key);
                check_row(
                    format!("avatar-{name}"),
                    crate::i18n::text(text),
                    on,
                    cx,
                    move |shell, cx| shell.apply_avatar_writes(vec![(key, Variant::Bool(!on))], cx),
                )
            }));
        }

        vec![
            section(self, t!("avatardock-section-collision"), collision, cx),
            section(self, t!("avatardock-section-packs"), packs, cx),
            section(self, t!("avatardock-section-clips"), clips, cx),
            section(self, t!("avatardock-section-abilities"), abilities, cx),
        ]
    }
}

/// A round radio mark, filled when chosen.
fn radio(on: bool) -> Div {
    let ring = tick(false).rounded_full().mt(px(2.));
    if on {
        ring.border_color(tokens::check_on())
            .child(div().size(px(6.)).rounded_full().bg(tokens::check_on()))
    } else {
        ring
    }
}
