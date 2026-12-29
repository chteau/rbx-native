use std::fmt;
use std::str::FromStr;

/// Whose character and motions a game without Roblox's files shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Look {
    /// Plain blocks and simple motions.
    Classic,
    /// The character and the motions made for RbxNative.
    #[default]
    RbxNative,
}

impl Look {
    pub const ALL: [Look; 2] = [Look::RbxNative, Look::Classic];

    /// What files and the command line call it.
    pub fn name(self) -> &'static str {
        match self {
            Look::Classic => "classic",
            Look::RbxNative => "rbxnative",
        }
    }

    /// What people read.
    pub fn title(self) -> &'static str {
        match self {
            Look::Classic => "Classic",
            Look::RbxNative => "RbxNative",
        }
    }
}

impl fmt::Display for Look {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Look {
    type Err = String;

    fn from_str(text: &str) -> Result<Look, String> {
        let found = Look::ALL
            .into_iter()
            .find(|look| look.name().eq_ignore_ascii_case(text.trim()));
        found.ok_or_else(|| format!("\"{text}\" is neither classic nor rbxnative"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_read_back_by_its_name() {
        for look in Look::ALL {
            assert_eq!(look.to_string().parse(), Ok(look));
        }
        assert_eq!("RbxNative".parse(), Ok(Look::default()));
        assert!("roblox".parse::<Look>().is_err());
    }
}
