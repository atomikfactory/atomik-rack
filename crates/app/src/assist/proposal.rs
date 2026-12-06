//! The proposal: what the assistant offers, in the shape the model writes and the cards show.
//!
//! A [`Proposal`] is a titled list of **items**, each a few ops (see
//! [`atomik_model::assist_ops`]) with the items it depends on. The user accepts all of it or
//! only checked items; an item that depends on another cannot be accepted without it
//! ([`closure`]), and unchecking an item unchecks what depends on it ([`uncheck`]).
//!
//! Everything here is plain data (serde): a proposal is app data, never part of the project.

use atomik_model::assist_ops::AssistOp;
use serde::{Deserialize, Serialize};

/// The most ops a proposal holds.
pub const MAX_OPS: usize = 200;
/// The most notes a proposal writes (inline and from drafts).
pub const MAX_NOTES: usize = 4_000;
/// The most proposals one request of the user may draft.
pub const MAX_PER_REQUEST: usize = 5;
/// The most items a proposal holds.
pub const MAX_ITEMS: usize = 40;

/// One checkable part of a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalItem {
    /// Unique in the proposal (`i1`).
    pub id: String,
    /// What the card says about it.
    pub title: String,
    /// The items that must be applied with it; each is listed before this one.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// What it does.
    pub ops: Vec<AssistOp>,
}

impl ProposalItem {
    /// Whether an op of the item takes something of the user's away.
    pub fn is_destructive(&self) -> bool {
        atomik_model::assist_ops::any_destructive(&self.ops)
    }
}

/// What a proposal touches, by alias or `$ref` (things it creates have only their ref), for the
/// views to mark.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touches {
    /// Tracks.
    pub tracks: Vec<String>,
    /// Devices.
    pub devices: Vec<String>,
    /// Clips.
    pub clips: Vec<String>,
}

/// A proposal as the model sees it and the card shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// `p7`.
    pub id: String,
    /// The user's request it answers (`r12`).
    pub request: String,
    /// The [`atomik_model::Document::revision`] it was drafted against; a song that has moved on
    /// is compiled again before anything is applied.
    pub base_revision: u64,
    /// When it was drafted (`2026-12-03T14:02:11Z`), as the caller wrote it.
    pub created: String,
    /// The card's title; the undo step is called `Assistant: <title>`.
    pub title: String,
    /// One or two sentences.
    pub summary: String,
    /// The checkable parts, dependencies first.
    pub items: Vec<ProposalItem>,
    /// What the ops touch.
    pub touches: Touches,
    /// Whether any op takes something away.
    pub destructive: bool,
}

/// A proposal the model asks to draft: [`Proposal`] without what the app works out.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalDraft {
    /// The request it answers.
    pub request: String,
    /// When it was drafted.
    pub created: String,
    /// The card's title.
    pub title: String,
    /// The summary.
    pub summary: String,
    /// The items.
    pub items: Vec<ProposalItem>,
}

/// Checks the shape of a list of items: ids unique and not empty, every dependency an item
/// listed before, every item with ops, and the size limits.
///
/// # Errors
/// A sentence for the model.
pub fn check_items(items: &[ProposalItem]) -> Result<(), String> {
    if items.is_empty() {
        return Err("a proposal needs at least one item".to_owned());
    }
    if items.len() > MAX_ITEMS {
        return Err(format!("a proposal holds at most {MAX_ITEMS} items"));
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut ops = 0;
    for item in items {
        if item.id.trim().is_empty() || item.id.len() > 16 {
            return Err("an item id is 1 to 16 characters".to_owned());
        }
        if seen.contains(&item.id.as_str()) {
            return Err(format!("the item id `{}` is used twice", item.id));
        }
        if item.title.trim().is_empty() {
            return Err(format!("item `{}` has no title", item.id));
        }
        if item.ops.is_empty() {
            return Err(format!("item `{}` has no ops", item.id));
        }
        for d in &item.depends_on {
            if !seen.contains(&d.as_str()) {
                return Err(format!(
                    "item `{}` depends on `{d}`, which is not an item listed before it",
                    item.id
                ));
            }
        }
        ops += item.ops.len();
        seen.push(&item.id);
    }
    if ops > MAX_OPS {
        return Err(format!(
            "a proposal holds at most {MAX_OPS} ops (this one has {ops})"
        ));
    }
    Ok(())
}

/// The ids of `chosen` and of everything they depend on, in item order.
///
/// # Errors
/// An id that is not an item.
pub fn closure(items: &[ProposalItem], chosen: &[String]) -> Result<Vec<String>, String> {
    let mut wanted = vec![false; items.len()];
    for id in chosen {
        let i = items
            .iter()
            .position(|it| &it.id == id)
            .ok_or_else(|| format!("`{id}` is not an item of this proposal"))?;
        wanted[i] = true;
    }
    // Dependencies are listed before their dependants, so one pass from the end finds them all.
    for i in (0..items.len()).rev() {
        if wanted[i] {
            for d in &items[i].depends_on {
                if let Some(j) = items.iter().position(|it| &it.id == d) {
                    wanted[j] = true;
                }
            }
        }
    }
    Ok(items
        .iter()
        .zip(wanted)
        .filter(|(_, w)| *w)
        .map(|(it, _)| it.id.clone())
        .collect())
}

/// What stays checked when `id` is unchecked: `checked` without `id` and without every item that
/// depends on it, directly or not.
pub fn uncheck(items: &[ProposalItem], checked: &[String], id: &str) -> Vec<String> {
    // An item stays when it is checked, is not `id`, and every item it depends on stays
    // (dependencies come first, so one pass is enough).
    let mut stays: Vec<&str> = Vec::new();
    for it in items {
        let keeps = it.id != id
            && checked.contains(&it.id)
            && it.depends_on.iter().all(|d| stays.contains(&d.as_str()));
        if keeps {
            stays.push(&it.id);
        }
    }
    stays.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, deps: &[&str]) -> ProposalItem {
        ProposalItem {
            id: id.to_owned(),
            title: format!("item {id}"),
            depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
            ops: vec![AssistOp::SetTempo { bpm: 100.0 }],
        }
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_closure_adds_dependencies_in_item_order() {
        let items = [
            item("i1", &[]),
            item("i2", &["i1"]),
            item("i3", &[]),
            item("i4", &["i2", "i3"]),
        ];
        assert_eq!(
            closure(&items, &ids(&["i4"])).unwrap(),
            ids(&["i1", "i2", "i3", "i4"])
        );
        assert_eq!(closure(&items, &ids(&["i2"])).unwrap(), ids(&["i1", "i2"]));
        assert_eq!(closure(&items, &ids(&["i3"])).unwrap(), ids(&["i3"]));
        assert!(closure(&items, &ids(&["i9"])).is_err());
        assert!(closure(&items, &[]).unwrap().is_empty());
    }

    #[test]
    fn unchecking_an_item_unchecks_what_depends_on_it() {
        let items = [
            item("i1", &[]),
            item("i2", &["i1"]),
            item("i3", &[]),
            item("i4", &["i2"]),
        ];
        let all = ids(&["i1", "i2", "i3", "i4"]);
        assert_eq!(uncheck(&items, &all, "i1"), ids(&["i3"]));
        assert_eq!(uncheck(&items, &all, "i2"), ids(&["i1", "i3"]));
        assert_eq!(uncheck(&items, &all, "i3"), ids(&["i1", "i2", "i4"]));
        assert_eq!(uncheck(&items, &all, "i9"), all);
    }

    #[test]
    fn the_shape_of_items_is_checked() {
        assert!(check_items(&[item("i1", &[]), item("i2", &["i1"])]).is_ok());
        assert!(check_items(&[]).is_err());
        assert!(
            check_items(&[item("i1", &[]), item("i1", &[])])
                .unwrap_err()
                .contains("twice")
        );
        assert!(
            check_items(&[item("i2", &["i1"]), item("i1", &[])])
                .unwrap_err()
                .contains("listed before")
        );
        assert!(check_items(&[item("i1", &["i1"])]).is_err());
        let mut empty = item("i1", &[]);
        empty.ops.clear();
        assert!(check_items(&[empty]).unwrap_err().contains("no ops"));
        let mut big = item("i1", &[]);
        big.ops = vec![AssistOp::SetTempo { bpm: 90.0 }; MAX_OPS + 1];
        assert!(check_items(&[big]).unwrap_err().contains("at most"));
    }

    #[test]
    fn a_proposal_is_json_in_the_shape_of_the_design() {
        let text = serde_json::json!({
            "id": "p7", "request": "r12", "base_revision": 18342, "created": "2026-12-03T14:02:11Z",
            "title": "Bassline", "summary": "Root-fifth bass.",
            "items": [{"id": "i1", "title": "New lane", "depends_on": [],
                "ops": [{"op": "add_note_lane", "track": "t2", "name": "AI: bass drop", "ref": "$L1"}]}],
            "touches": {"tracks": ["t2"], "devices": [], "clips": []},
            "destructive": false
        });
        let p: Proposal = serde_json::from_value(text.clone()).unwrap();
        assert_eq!(p.items[0].ops[0].name(), "add_note_lane");
        let back = serde_json::to_value(&p).unwrap();
        assert_eq!(back["items"][0]["ops"][0]["v"], 1);
        assert_eq!(serde_json::from_value::<Proposal>(back).unwrap(), p);
    }
}
