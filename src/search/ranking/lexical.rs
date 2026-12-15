//! Lexical strength of the text branch: one definition evaluated in Rust by the
//! in-memory repository and mirrored by the PostgreSQL search SQL, which is
//! generated from the same constants.

/// Weight of a query term group found as a substring of the station name.
pub const SUBSTRING_WEIGHT: f64 = 0.5;
/// Bonus for an ordered station-name phrase taken from the original command.
pub const ORDERED_NAME_BONUS: f64 = 2.0;

/// Signals of one station's text match, counted per query term group so that a
/// word and its transliterations count once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSignals {
    /// Groups matched exactly in the station text or by name similarity.
    pub matched_groups: usize,
    /// Groups with a variant contained in the station name.
    pub substring_groups: usize,
    /// Groups with a variant equal to a name token.
    pub name_token_groups: usize,
    /// Number of tokens in the station name.
    pub name_token_count: usize,
    /// Whether an ordered station-name phrase of the command occurs in the name.
    pub ordered_name_match: bool,
}

impl TextSignals {
    /// Ranking key of the text branch.
    ///
    /// Matched groups carry the full weight; substrings count half; a name whose
    /// tokens cover every core term earns `1 / token count`, so shorter names win;
    /// an ordered phrase from a "play station X" command dominates. The sum is
    /// normalized by the number of core terms (at least one). The operation order
    /// matches the generated SQL expression, keeping both stores identical.
    pub fn strength(&self, core_term_count: usize) -> f64 {
        let name_bonus = if core_term_count > 0 && self.name_token_groups >= core_term_count {
            1.0 / self.name_token_count.max(1) as f64
        } else {
            0.0
        };
        let ordered_bonus = if self.ordered_name_match {
            ORDERED_NAME_BONUS
        } else {
            0.0
        };
        (self.matched_groups as f64
            + self.substring_groups as f64 * SUBSTRING_WEIGHT
            + name_bonus
            + ordered_bonus)
            / core_term_count.max(1) as f64
    }
}

/// Lowercased alphanumeric tokens of `text`, split on every non-alphanumeric run.
///
/// This is the Rust form of the SQL split `regexp_split_to_table(lower(value), '[^[:alnum:]]+')`
/// and, unlike [`crate::search::tokenize`], does not split camelCase words.
pub fn alphanumeric_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for character in text.to_lowercase().chars() {
        if character.is_alphanumeric() {
            current.push(character);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Lowercased name tokens used by the name-coverage bonus.
pub fn name_tokens(name: &str) -> Vec<String> {
    alphanumeric_tokens(name)
}

/// Lowercased name with every non-alphanumeric run folded into one space, the Rust
/// form of `regexp_replace(lower(name), '[^[:alnum:]]+', ' ', 'g')`.
pub fn normalized_name(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut in_separator = false;
    for character in name.to_lowercase().chars() {
        if character.is_alphanumeric() {
            normalized.push(character);
            in_separator = false;
        } else if !in_separator {
            normalized.push(' ');
            in_separator = true;
        }
    }
    normalized
}
