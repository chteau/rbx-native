//! What the developer decided about ads: a TOML file when the game is
//! exported, and a part of its bundle after that.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::shop::products::Side;

/// Google's own ids for trying ads out: they pay nothing, and clicking them
/// gets nobody's account closed.
const TEST_ANDROID: [&str; 3] = [
    "ca-app-pub-3940256099942544~3347511713",
    "ca-app-pub-3940256099942544/5224354917",
    "ca-app-pub-3940256099942544/1033173712",
];
const TEST_IOS: [&str; 3] = [
    "ca-app-pub-3940256099942544~1458002511",
    "ca-app-pub-3940256099942544/1712485313",
    "ca-app-pub-3940256099942544/4411468910",
];

/// One phone's ids at AdMob.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    pub app: String,
    pub rewarded: Option<String>,
    pub interstitial: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ads {
    /// Off, there is nothing of ads in the app.
    pub on: bool,
    /// Without ids of its own a phone shows Google's test ads.
    pub android: Option<Units>,
    pub ios: Option<Units>,
    /// Ads between rounds, which cover the game without anybody asking for
    /// one.
    pub interstitials: bool,
    /// Ads by what Google knows of the player, where they agreed to it.
    pub personalized: bool,
    /// Where players write to about an ad: `mailto:` or `https://`.
    pub report: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    report: String,
    #[serde(default)]
    interstitials: bool,
    #[serde(default)]
    personalized: bool,
    android: Option<Units>,
    ios: Option<Units>,
}

fn test([app, rewarded, interstitial]: [&str; 3]) -> Units {
    Units {
        app: app.into(),
        rewarded: Some(rewarded.into()),
        interstitial: Some(interstitial.into()),
    }
}

impl Units {
    /// `ca-app-pub-<digits>~<digits>`, and `/` for a unit. They end up in the
    /// app's manifest, where a wrong one ends the app as it starts.
    fn check(&self) -> Result<(), String> {
        let fits = |id: &str, mark: char| {
            let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            id.strip_prefix("ca-app-pub-")
                .and_then(|rest| rest.split_once(mark))
                .is_some_and(|(whose, what)| digits(whose) && digits(what))
        };
        if !fits(&self.app, '~') {
            return Err(format!(
                "{:?} is not an AdMob app id: those look like ca-app-pub-1234567890~1234567890",
                self.app
            ));
        }
        for unit in [&self.rewarded, &self.interstitial].into_iter().flatten() {
            if !fits(unit, '/') {
                return Err(format!(
                    "{unit:?} is not an AdMob ad unit: those look like \
                     ca-app-pub-1234567890/1234567890"
                ));
            }
        }
        Ok(())
    }

    fn to_json(&self) -> Value {
        json!({ "app": self.app, "rewarded": self.rewarded, "interstitial": self.interstitial })
    }

    fn from_json(value: &Value) -> Option<Units> {
        let text = |name: &str| value[name].as_str().map(str::to_owned);
        let units = Units {
            app: text("app")?,
            rewarded: text("rewarded"),
            interstitial: text("interstitial"),
        };
        units.check().ok().map(|()| units)
    }
}

impl Ads {
    /// Reads a developer's `ads.toml`.
    pub fn read(text: &str) -> Result<Ads, String> {
        let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
        let ads = Ads {
            on: true,
            android: file.android,
            ios: file.ios,
            interstitials: file.interstitials,
            personalized: file.personalized,
            report: file.report,
        };
        ads.check()?;
        Ok(ads)
    }

    /// Google's test ads on both phones.
    pub fn test() -> Ads {
        Ads {
            on: true,
            interstitials: true,
            report: "https://support.google.com/admob/answer/9493252".into(),
            ..Ads::default()
        }
    }

    fn check(&self) -> Result<(), String> {
        for units in [&self.android, &self.ios].into_iter().flatten() {
            units.check()?;
        }
        let address = ["mailto:", "https://"].iter().any(|start| {
            let rest = self.report.strip_prefix(start);
            rest.is_some_and(|rest| rest.contains('.'))
        });
        let clean = |c: char| c.is_ascii_graphic();
        if !address || !self.report.chars().all(clean) {
            return Err(
                "report is where players write to about a bad ad: mailto:you@example.com or \
                 https://example.com/ads"
                    .into(),
            );
        }
        Ok(())
    }

    /// The ids for the phone `side` is the store of, test ones without any of
    /// the developer's.
    pub fn units(&self, side: Side) -> Option<Units> {
        match side {
            Side::Google => Some(self.android.clone().unwrap_or_else(|| test(TEST_ANDROID))),
            Side::Apple => Some(self.ios.clone().unwrap_or_else(|| test(TEST_IOS))),
            Side::Test => None,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "on": self.on,
            "android": self.android.as_ref().map(Units::to_json),
            "ios": self.ios.as_ref().map(Units::to_json),
            "interstitials": self.interstitials,
            "personalized": self.personalized,
            "report": self.report,
        })
    }

    /// What `value` has of it; anything that doesn't hold up is no ads.
    pub fn from_json(value: &Value) -> Ads {
        let flag = |name: &str| value[name].as_bool().unwrap_or(false);
        let ads = Ads {
            on: flag("on"),
            android: Units::from_json(&value["android"]),
            ios: Units::from_json(&value["ios"]),
            interstitials: flag("interstitials"),
            personalized: flag("personalized"),
            report: value["report"].as_str().unwrap_or_default().to_owned(),
        };
        match ads.on && ads.check().is_ok() {
            true => ads,
            false => Ads::default(),
        }
    }
}
