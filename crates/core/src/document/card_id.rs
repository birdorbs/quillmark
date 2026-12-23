//! Card identity: the `$id` grammar, and the mint that gives every composable
//! card one. Why the mint is deterministic: `prose/INVARIANTS.md` § "The
//! content model".

use std::collections::HashSet;

use sha2::{Digest, Sha256};

use super::Card;
use super::base::value_hash;
use super::wire::CardWire;
use crate::error::{Diagnostic, Severity, diag_args};
use crate::path::DocPath;

/// The diagnostic code a parse's re-minted card id rides.
pub const CARD_ID_REMINTED: &str = "parse::card_id_reminted";

/// The warning a parse owes a card whose spelled `$id` it replaced: one
/// outside the grammar, or one an earlier card holds. The caller anchors it
/// at the card.
pub(crate) fn reminted_warning(spelled: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!("card id `{spelled}` was replaced with a new one: it is not a card id, or an earlier card holds it"),
    )
    .with_code(CARD_ID_REMINTED.to_string())
    .with_hint(format!(
        "A card id is 1 to {MAX_CARD_ID_LEN} of [A-Za-z0-9_-], opening with a letter or digit, and unique in the document. \
         Leave `$id` out of a new card and one is minted."
    ))
    .with_args(diag_args! { "id" => spelled })
}

/// The longest `$id` a card carries.
pub const MAX_CARD_ID_LEN: usize = 64;

/// Whether `id` is a card id: 1 to [`MAX_CARD_ID_LEN`] ASCII letters, digits,
/// `_` and `-`, opening with a letter or digit.
pub fn is_card_id(id: &str) -> bool {
    id.len() <= MAX_CARD_ID_LEN
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The base32 letters a minted id spells, without `l`, `o`, `0` or `1`.
const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// The `n`th token of the mint sequence `seed` opens: `c` and five letters of
/// the hash of the two. Never a function of a clock or a counter outside the
/// document, and shaped so it reads as no ordinal.
fn token(seed: &str, n: usize) -> String {
    let digest = Sha256::digest(format!("quillmark/card-id\n{seed}{n}").as_bytes());
    let bits = u64::from_be_bytes(
        digest[..8]
            .try_into()
            .expect("a SHA-256 digest is 32 bytes"),
    );
    let mut out = String::from("c");
    for k in 0..5 {
        out.push(char::from(ALPHABET[((bits >> (59 - 5 * k)) & 31) as usize]));
    }
    out
}

/// The mint over one document: each call takes the next token of the
/// sequence that `taken` does not hold, and holds it.
struct Mint {
    seed: String,
    taken: HashSet<String>,
    next: usize,
}

impl Mint {
    fn new(seed: String, taken: HashSet<String>) -> Self {
        Mint {
            seed,
            taken,
            next: 0,
        }
    }

    fn mint(&mut self) -> String {
        loop {
            let id = token(&self.seed, self.next);
            self.next += 1;
            if self.taken.insert(id.clone()) {
                return id;
            }
        }
    }
}

/// A card the settle gave a new id where it spelled one: its index and the id
/// it spelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reminted {
    pub index: usize,
    pub spelled: String,
}

/// Give every card of a document read whole a card id no other holds: one it
/// spells that is valid and no earlier card holds stays, and every other card
/// mints by position alone, so equal markdown parses to equal ids. Returns
/// each card that spelled an id it did not keep.
pub(crate) fn settle(cards: &mut [Card]) -> Vec<Reminted> {
    let (needs, reminted, held) = claims(cards);
    mint_onto(cards, &needs, Mint::new(String::new(), held));
    reminted
}

/// [`settle`] for the cards a write leaves, past `reserved` and seeded by the
/// ids they hold and the content of the ones that mint: a removed card's id
/// returns only to an equal card placed where it was among the same cards.
pub(crate) fn settle_written(cards: &mut [Card], reserved: &HashSet<String>) -> Vec<Reminted> {
    let (needs, reminted, mut held) = claims(cards);
    if !needs.is_empty() {
        held.extend(reserved.iter().cloned());
        let seed = seed(cards, &needs);
        mint_onto(cards, &needs, Mint::new(seed, held));
    }
    reminted
}

fn seed(cards: &[Card], needs: &[usize]) -> String {
    let mut minting = needs.iter().peekable();
    let parts = cards.iter().enumerate().map(|(index, card)| {
        if minting.next_if_eq(&&index).is_some() {
            serde_json::to_value(CardWire::from(card)).expect("a card serializes")
        } else {
            card.id().into()
        }
    });
    format!(
        "{}\n",
        value_hash(&serde_json::Value::Array(parts.collect()))
    )
}

/// The index of each card that keeps no id, each card that spelled one it does
/// not keep, and the ids the rest hold.
fn claims(cards: &[Card]) -> (Vec<usize>, Vec<Reminted>, HashSet<String>) {
    let mut held: HashSet<String> = HashSet::new();
    let mut needs = Vec::new();
    let mut reminted = Vec::new();
    for (index, card) in cards.iter().enumerate() {
        match card.id() {
            Some(id) if is_card_id(id) && held.insert(id.to_string()) => {}
            Some(id) => {
                reminted.push(Reminted {
                    index,
                    spelled: id.to_string(),
                });
                needs.push(index);
            }
            None => needs.push(index),
        }
    }
    (needs, reminted, held)
}

fn mint_onto(cards: &mut [Card], needs: &[usize], mut mint: Mint) {
    for &index in needs {
        cards[index].payload_mut().set_id(mint.mint());
    }
}

/// A [`reminted_warning`] for each of `reminted`, at its card in `cards`.
pub(crate) fn report(cards: &[Card], reminted: &[Reminted], warnings: &mut Vec<Diagnostic>) {
    warnings.extend(reminted.iter().map(|r| {
        let at = DocPath::card(cards[r.index].kind(), r.index);
        reminted_warning(&r.spelled).with_path(at.to_string())
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minted_id_is_a_card_id_and_the_sequence_does_not_repeat_early() {
        // A row stored with no ids is given these on every load.
        assert_eq!([0, 1].map(|n| token("", n)), ["c7v2vm", "cn6hxp"]);
        let tokens: HashSet<String> = (0..1000).map(|n| token("", n)).collect();
        assert_eq!(tokens.len(), 1000);
        assert!(tokens.iter().all(|t| is_card_id(t) && t.len() == 6));
    }

    #[test]
    fn the_grammar() {
        for ok in [
            "c3kq9f",
            "intro",
            "0d8e2b9c-6f6a-4e8b-9a8d-2a6f1d1c3b4e",
            "a_b",
        ] {
            assert!(is_card_id(ok), "{ok}");
        }
        for bad in ["", "-a", "_a", "a b", "a.b", "é", &"a".repeat(65)] {
            assert!(!is_card_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_mint_skips_what_is_taken() {
        let at = |n| token("", n);
        let mut mint = Mint::new(String::new(), [at(0), at(2)].into_iter().collect());
        assert_eq!((mint.mint(), mint.mint()), (at(1), at(3)));
    }

    #[test]
    fn a_blank_id_is_no_id() {
        let fence = |id: &str| format!("~~~\n$kind: item\n$id:{id}\n~~~\n");
        let md = format!(
            "~~~\n$quill: q\n~~~\n\n{}\n{}\n{}",
            fence(""),
            fence(" ~"),
            fence(" null")
        );
        let parsed = crate::document::Document::parse(&md).expect("parses");
        let ids: Vec<&str> = parsed
            .document
            .cards()
            .iter()
            .filter_map(|c| c.id())
            .collect();
        assert_eq!(ids, [0, 1, 2].map(|n| token("", n)));
        assert!(
            parsed
                .warnings
                .iter()
                .all(|w| w.code.as_deref() != Some(CARD_ID_REMINTED))
        );
    }
}
