//! Livestock kinds, breeds and labels. Mirrors
//! `src/lib/farm/livestock-breed-options.ts` and `src/lib/utils/growth-utils.ts`.

use serde::{Deserialize, Serialize};

/// `enum LivestockType` from the Prisma schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LivestockType {
    PoultryBroiler,
    PoultryLayer,
    Cattle,
    SheepGoat,
    Pig,
    Other,
}

impl LivestockType {
    pub const ALL: [LivestockType; 6] = [
        LivestockType::PoultryBroiler,
        LivestockType::PoultryLayer,
        LivestockType::Cattle,
        LivestockType::SheepGoat,
        LivestockType::Pig,
        LivestockType::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LivestockType::PoultryBroiler => "POULTRY_BROILER",
            LivestockType::PoultryLayer => "POULTRY_LAYER",
            LivestockType::Cattle => "CATTLE",
            LivestockType::SheepGoat => "SHEEP_GOAT",
            LivestockType::Pig => "PIG",
            LivestockType::Other => "OTHER",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == s)
    }

    /// `LIVESTOCK_CATEGORY_OPTIONS` label.
    pub fn category_label(self) -> &'static str {
        match self {
            LivestockType::PoultryBroiler => "Poultry (Meat)",
            LivestockType::PoultryLayer => "Poultry (Eggs)",
            LivestockType::Cattle => "Cattle / Livestock",
            LivestockType::SheepGoat => "Sheep / Goat",
            LivestockType::Pig => "Pig / Swine",
            LivestockType::Other => "Other / Generic",
        }
    }

    /// `BREED_OPTIONS_BY_CATEGORY[type]` as (label, value) pairs.
    pub fn breeds(self) -> &'static [(&'static str, &'static str)] {
        match self {
            LivestockType::PoultryBroiler => &[("White Broiler (Cobb 500 / Ross 308)", "ross_308")],
            LivestockType::PoultryLayer => &[
                ("Brown Layer (ISA Brown / Lohmann)", "isa_brown"),
                ("Black Layer (Bovans Black)", "bovans_black"),
            ],
            LivestockType::Cattle => &[
                (
                    "Local Zebu / Sanga / White Fulani",
                    "local_zebu_sanga_white_fulani",
                ),
                ("Ndama / Brown Crosses", "ndama_brown_crosses"),
            ],
            LivestockType::SheepGoat => &[
                ("West African Dwarf (Local)", "west_african_dwarf"),
                ("Sahelian / Northern Cross", "sahelian_northern_cross"),
            ],
            LivestockType::Pig => &[
                ("Large White / Landrace", "large_white"),
                ("Ashanti Black / Local Cross", "ashanti_black_local_cross"),
            ],
            LivestockType::Other => &[],
        }
    }
}

/// `normalizeBreedValue`.
pub fn normalize_breed_value(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    // replace(/[\s/-]+/g, '_'): collapse each run of whitespace, '/' or '-' into one '_'.
    let mut normalized = String::with_capacity(lower.len());
    let mut in_run = false;
    for c in lower.chars() {
        if c.is_whitespace() || c == '/' || c == '-' {
            if !in_run {
                normalized.push('_');
            }
            in_run = true;
        } else {
            normalized.push(c);
            in_run = false;
        }
    }
    let alias = match normalized.as_str() {
        "broiler" | "ross_308" | "cobb_500" | "hubbard" => Some("ross_308"),
        "layer" | "isa_brown" | "isa" | "lohmann" | "leghorn" => Some("isa_brown"),
        "bovans_black" => Some("bovans_black"),
        "large_white" | "landrace" => Some("large_white"),
        _ => None,
    };
    alias.map(str::to_owned).unwrap_or(normalized)
}

/// `getBreedDisplayName`: the option label, else the raw value.
pub fn breed_display_name(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let normalized = normalize_breed_value(value);
    LivestockType::ALL
        .iter()
        .flat_map(|t| t.breeds().iter())
        .find(|(_, v)| *v == normalized)
        .map(|(label, _)| (*label).to_owned())
        .unwrap_or_else(|| value.to_owned())
}

/// `formatLivestockType`: "POULTRY_BROILER" → "Poultry Broiler".
pub fn format_livestock_type(value: &str) -> String {
    if value.is_empty() {
        return "Unknown".into();
    }
    value
        .replace('_', " ")
        .to_lowercase()
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `getLivestockUnit`: plural unit name used in count fields.
pub fn livestock_unit(value: &str) -> &'static str {
    match value {
        "" => "units",
        "POULTRY_BROILER" => "broilers",
        "POULTRY_LAYER" => "layers",
        "CATTLE" => "cattle",
        "PIG" => "pigs",
        "SHEEP_GOAT" => "sheep/goats",
        v if v.starts_with("POULTRY") => "birds",
        _ => "head",
    }
}

/// `statusLabel` from the flocks screen.
pub fn status_label(status: &str) -> String {
    let value = status.to_lowercase();
    match value.as_str() {
        "active" => "Active".into(),
        "completed" => "Completed".into(),
        "inactive" => "Inactive".into(),
        "" => "Unknown".into(),
        _ => {
            let mut c = value.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        }
    }
}

/// `Number.toLocaleString()` in en-US for whole numbers: 12000 -> "12,000".
pub fn group_thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        out.insert(0, '-');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_breeds_like_the_web() {
        assert_eq!(normalize_breed_value("Ross 308"), "ross_308");
        assert_eq!(normalize_breed_value("  Cobb-500 "), "ross_308");
        assert_eq!(normalize_breed_value("ISA Brown"), "isa_brown");
        assert_eq!(normalize_breed_value("Leghorn"), "isa_brown");
        assert_eq!(normalize_breed_value("Large White"), "large_white");
        assert_eq!(normalize_breed_value("a / - b"), "a_b");
        assert_eq!(normalize_breed_value("Kuroiler"), "kuroiler");
        assert_eq!(normalize_breed_value(""), "");
    }

    #[test]
    fn breed_labels_fall_back_to_the_raw_value() {
        assert_eq!(
            breed_display_name("broiler"),
            "White Broiler (Cobb 500 / Ross 308)"
        );
        assert_eq!(breed_display_name("Kuroiler"), "Kuroiler");
        assert_eq!(breed_display_name(""), "");
    }

    #[test]
    fn type_labels_and_units() {
        assert_eq!(format_livestock_type("POULTRY_BROILER"), "Poultry Broiler");
        assert_eq!(format_livestock_type("SHEEP_GOAT"), "Sheep Goat");
        assert_eq!(format_livestock_type(""), "Unknown");
        assert_eq!(livestock_unit("POULTRY_LAYER"), "layers");
        assert_eq!(livestock_unit("SHEEP_GOAT"), "sheep/goats");
        assert_eq!(livestock_unit("OTHER"), "head");
        assert_eq!(livestock_unit(""), "units");
    }

    #[test]
    fn status_labels() {
        assert_eq!(status_label("active"), "Active");
        assert_eq!(status_label("COMPLETED"), "Completed");
        assert_eq!(status_label("sold"), "Sold");
        assert_eq!(status_label(""), "Unknown");
    }

    #[test]
    fn every_type_round_trips() {
        for t in LivestockType::ALL {
            assert_eq!(LivestockType::parse(t.as_str()), Some(t));
            assert_eq!(
                serde_json::to_string(&t).unwrap(),
                format!("\"{}\"", t.as_str())
            );
        }
        assert!(LivestockType::Other.breeds().is_empty());
    }

    #[test]
    fn groups_thousands() {
        for (n, s) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (-1234567, "-1,234,567"),
        ] {
            assert_eq!(group_thousands(n), s);
        }
    }
}
