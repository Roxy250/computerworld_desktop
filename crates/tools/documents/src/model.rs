//! What is typed in, and saving it. ID and death certificate numbers are
//! never written to a file.

use serde::{Deserialize, Serialize};

/// Head of the family plus four generations below.
pub const MAX_GENERATIONS: usize = 5;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    pub dob: String,
    pub female: bool,
    pub deceased: bool,
    /// Typed by hand when the automatic word is not right.
    pub relation: String,
    #[serde(skip)]
    pub id_number: String,
    #[serde(skip)]
    pub death_certificate: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    /// Two-sided tree: this person is my father or mother.
    pub my_parent: bool,
    pub married: bool,
    pub member: Person,
    pub spouse: Person,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tree {
    pub title: String,
    pub subtitle: String,
    pub house: String,
    pub village: String,
    pub survey: String,
    pub two_sided: bool,
    /// One family: the head. Two-sided: the oldest on the father's side.
    pub head: Node,
    /// Two-sided only: the oldest on the mother's side, and the centre.
    pub mother_side: Node,
    pub me: Person,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            house: String::new(),
            village: String::new(),
            survey: String::new(),
            two_sided: false,
            head: Node {
                married: true,
                spouse: Person {
                    female: true,
                    ..Person::default()
                },
                ..Node::default()
            },
            mother_side: Node {
                married: true,
                spouse: Person {
                    female: true,
                    ..Person::default()
                },
                ..Node::default()
            },
            me: Person::default(),
        }
    }
}

impl Node {
    pub fn child(female: bool) -> Self {
        Self {
            member: Person {
                female,
                ..Person::default()
            },
            spouse: Person {
                female: !female,
                ..Person::default()
            },
            ..Self::default()
        }
    }

    /// Steps down to the person marked as my parent.
    pub fn parent_depth(&self) -> Option<usize> {
        if self.my_parent {
            return Some(0);
        }
        if !self.married {
            return None;
        }
        self.children
            .iter()
            .find_map(|c| c.parent_depth())
            .map(|d| d + 1)
    }

    /// The node reached by following child positions.
    pub fn at_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        match path.split_first() {
            None => Some(self),
            Some((&first, rest)) => self.children.get_mut(first)?.at_mut(rest),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_never_saved() {
        let mut tree = Tree::default();
        tree.head.member.name = "ಶ್ರೀನಿವಾಸ".to_owned();
        tree.head.member.id_number = "1234 5678".to_owned();
        tree.head.spouse.death_certificate = "DC-99".to_owned();
        tree.head.children.push(Node::child(false));
        let text = toml::to_string(&tree).unwrap_or_default();
        assert!(!text.contains("1234") && !text.contains("DC-99"));
        let back: Tree = toml::from_str(&text).unwrap_or_default();
        assert_eq!(back.head.member.name, tree.head.member.name);
        assert_eq!(back.head.children.len(), 1);
    }
}
