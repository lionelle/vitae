//! `private.yml`: contact details. Read only by `vitae render --contact`;
//! never exported, never in a CV rendered without that flag.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The file this module maps.
pub const FILE: &str = "private.yml";

/// Contact details for a CV built on your own machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Private {
    /// Phone number, as it should print.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// Email address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Postal address, one line per item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub address: Vec<String>,
}

impl Private {
    /// Every value in the file. The privacy tests check none of these ever
    /// appears in exported or contact-free output.
    #[must_use]
    pub fn values(&self) -> Vec<&str> {
        let mut values: Vec<&str> = self
            .phone
            .iter()
            .chain(&self.email)
            .map(String::as_str)
            .collect();
        values.extend(self.address.iter().map(String::as_str));
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_private_parses_and_lists_values() {
        let yaml = "phone: 555-0100\nemail: a@example.com\naddress:\n- 1 Main St\n- Town\n";
        let private: Private = serde_norway::from_str(yaml).unwrap();
        assert_eq!(
            private.values(),
            ["555-0100", "a@example.com", "1 Main St", "Town"]
        );
        assert_eq!(serde_norway::to_string(&private).unwrap(), yaml);
    }

    #[test]
    fn test_private_empty_and_unknown_field() {
        assert_eq!(Private::default().values(), Vec::<&str>::new());
        assert!(serde_norway::from_str::<Private>("fax: 1\n").is_err());
    }
}
