//! The query language of `CollectionService:CreateCollection`, as a live
//! server answers it (the CreateCollection golden):
//!
//! - a class name matches that class and its subclasses (`BasePart` takes a
//!   `Part`), `.Tag` a tag, `#Name` a name, `[Prop = value]` a property and
//!   `[$Attr = value]` an attribute, compared with `=`, `<`, `>`, `<=` or
//!   `>=` against a string, a number or `true`/`false`;
//! - filters written next to each other, with or without spaces, all have to
//!   hold (`Part Part` is a `Part`, `Workspace Part` matches nothing);
//! - `>` and `>>` step to the parent and to any ancestor, never reaching the
//!   collection's root, so `Workspace > Part` matches nothing under the
//!   default root; a leading `> Part` is a child of the root itself;
//! - `,` separates alternatives.
//!
//! The messages for a query that doesn't parse are the live ones for the
//! cases the golden covers (an empty query or alternative, a lone filter
//! character, a missing filter after a combinator, a trailing character, a
//! property with no comparison, a property whose type doesn't compare).

use rbx_dom::Variant;
use rbx_reflection::ReflectionDatabase;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Combinator {
    Child,
    Descendant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Literal {
    Str(String),
    Num(f64),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Filter {
    Class(String),
    Tag(String),
    Name(String),
    Property {
        name: String,
        attribute: bool,
        op: Op,
        value: Literal,
    },
}

/// One alternative: the subject's filters, then each ancestor step nearest
/// first, then how the leftmost step hangs off the root when the query
/// starts with a combinator.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Selector {
    pub(crate) subject: Vec<Filter>,
    pub(crate) ancestors: Vec<(Combinator, Vec<Filter>)>,
    pub(crate) anchor: Option<Combinator>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Query(pub(crate) Vec<Selector>);

const NOTHING: &str = "Expected at least one combinator or a filter";
const NO_FILTER: &str = "Expected at least one filter";
const NO_OPERATOR: &str = "comparison operator expected after property name";

/// The property types a `[Prop = value]` filter compares.
const COMPARABLE: &[&str] = &[
    "bool", "string", "float", "double", "int", "int64", "number",
];

struct Parser<'a> {
    chars: Vec<char>,
    at: usize,
    database: &'a ReflectionDatabase,
}

impl Query {
    pub(crate) fn parse(text: &str, database: &ReflectionDatabase) -> Result<Query, String> {
        let mut parser = Parser {
            chars: text.chars().collect(),
            at: 0,
            database,
        };
        let mut selectors = vec![parser.selector()?];
        loop {
            parser.spaces();
            match parser.peek() {
                None => break,
                Some(',') => {
                    parser.at += 1;
                    selectors.push(parser.selector()?);
                }
                Some(c) => return Err(format!("Unexpected trailing character: '{c}'")),
            }
        }
        Ok(Query(selectors))
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    fn combinator(&mut self) -> Option<Combinator> {
        self.spaces();
        if self.peek() != Some('>') {
            return None;
        }
        self.at += 1;
        if self.peek() == Some('>') {
            self.at += 1;
            return Some(Combinator::Descendant);
        }
        Some(Combinator::Child)
    }

    fn selector(&mut self) -> Result<Selector, String> {
        let anchor = self.combinator();
        self.spaces();
        let at_end = matches!(self.peek(), None | Some(','));
        if anchor.is_none() && at_end {
            return Err(NOTHING.into());
        }
        let mut steps = vec![self.compound()?];
        let mut joins = Vec::new();
        while let Some(combinator) = self.combinator() {
            joins.push(combinator);
            steps.push(self.compound()?);
        }
        let subject = steps.pop().expect("one compound at least");
        let ancestors = joins
            .into_iter()
            .rev()
            .zip(steps.into_iter().rev())
            .collect();
        Ok(Selector {
            subject,
            ancestors,
            anchor,
        })
    }

    /// Filters up to the next combinator, comma or the end.
    fn compound(&mut self) -> Result<Vec<Filter>, String> {
        let mut filters = Vec::new();
        loop {
            self.spaces();
            let Some(c) = self.peek() else { break };
            let filter = match c {
                '.' => {
                    self.at += 1;
                    Filter::Tag(self.word().ok_or("Expected identifier for a tag name")?)
                }
                '#' => {
                    self.at += 1;
                    Filter::Name(self.word().ok_or("Expected identifier for a name")?)
                }
                '[' => {
                    self.at += 1;
                    self.property()?
                }
                c if is_word(c) => Filter::Class(self.word().expect("starts a word")),
                _ => break,
            };
            filters.push(filter);
        }
        if filters.is_empty() {
            return Err(NO_FILTER.into());
        }
        Ok(filters)
    }

    fn word(&mut self) -> Option<String> {
        let start = self.at;
        while self.peek().is_some_and(is_word) {
            self.at += 1;
        }
        (self.at > start).then(|| self.chars[start..self.at].iter().collect())
    }

    /// `[Name op value]`, after the `[`.
    fn property(&mut self) -> Result<Filter, String> {
        self.spaces();
        let attribute = self.peek() == Some('$');
        if attribute {
            self.at += 1;
        }
        let name = self
            .word()
            .ok_or("Expected identifier for a property name")?;
        self.spaces();
        let op = match (self.peek(), self.chars.get(self.at + 1).copied()) {
            (Some('<'), Some('=')) => Op::Le,
            (Some('>'), Some('=')) => Op::Ge,
            (Some('='), _) => Op::Eq,
            (Some('<'), _) => Op::Lt,
            (Some('>'), _) => Op::Gt,
            _ => return Err(NO_OPERATOR.into()),
        };
        self.at += if matches!(op, Op::Le | Op::Ge) { 2 } else { 1 };
        self.spaces();
        let value = self.literal()?;
        self.spaces();
        if self.peek() != Some(']') {
            return Err("Expected ']' after the value".into());
        }
        self.at += 1;
        if !attribute {
            if let Some(kind) = self.property_type(&name) {
                if !COMPARABLE.contains(&kind.as_str()) {
                    return Err(format!(
                        "Property {name} of type {kind} is not supported for comparison"
                    ));
                }
            }
        }
        Ok(Filter::Property {
            name,
            attribute,
            op,
            value,
        })
    }

    fn literal(&mut self) -> Result<Literal, String> {
        if let Some(quote @ ('"' | '\'')) = self.peek() {
            self.at += 1;
            let start = self.at;
            while self.peek().is_some_and(|c| c != quote) {
                self.at += 1;
            }
            if self.peek().is_none() {
                return Err("Unterminated string".into());
            }
            let text = self.chars[start..self.at].iter().collect();
            self.at += 1;
            return Ok(Literal::Str(text));
        }
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| is_word(c) || matches!(c, '.' | '-' | '+'))
        {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at].iter().collect();
        match text.as_str() {
            "true" => Ok(Literal::Bool(true)),
            "false" => Ok(Literal::Bool(false)),
            _ => text
                .parse()
                .map(Literal::Num)
                .map_err(|_| "Expected a value after the comparison operator".to_string()),
        }
    }

    /// The type of the first class (by name) that has a property `name`:
    /// `Size` is `BasePart`'s Vector3 before `GuiObject`'s UDim2.
    fn property_type(&self, name: &str) -> Option<String> {
        let mut classes: Vec<&str> = self.database.class_names().collect();
        classes.sort_unstable();
        classes.into_iter().find_map(|class| {
            self.database
                .class(class)?
                .properties
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.value_type.clone())
        })
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A property or attribute value as a filter compares it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl Value {
    pub(crate) fn of_variant(variant: &Variant) -> Option<Value> {
        Some(match variant {
            Variant::String(s) => Value::Str(s.clone()),
            Variant::Bool(b) => Value::Bool(*b),
            Variant::Float32(n) => Value::Num(f64::from(*n)),
            Variant::Float64(n) => Value::Num(*n),
            Variant::Int32(n) => Value::Num(f64::from(*n)),
            Variant::Int64(n) => Value::Num(*n as f64),
            _ => return None,
        })
    }
}

/// Whether `value` passes `op` against `literal`; a value of another kind
/// never does.
pub(crate) fn compare(value: &Value, op: Op, literal: &Literal) -> bool {
    use std::cmp::Ordering;
    let order = match (value, literal) {
        (Value::Num(a), Literal::Num(b)) => a.partial_cmp(b),
        (Value::Str(a), Literal::Str(b)) => Some(a.as_str().cmp(b.as_str())),
        (Value::Bool(a), Literal::Bool(b)) => return op == Op::Eq && a == b,
        _ => None,
    };
    order.is_some_and(|o| match op {
        Op::Eq => o == Ordering::Equal,
        Op::Lt => o == Ordering::Less,
        Op::Gt => o == Ordering::Greater,
        Op::Le => o != Ordering::Greater,
        Op::Ge => o != Ordering::Less,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Query, String> {
        Query::parse(text, &rbx_reflection::ReflectionDatabase::embedded())
    }

    /// The live server's messages (CreateCollection `make_*`).
    #[test]
    fn a_bad_query_says_what_the_live_server_says() {
        let err = |text: &str| parse(text).unwrap_err();
        for empty in ["", " ", "Part,"] {
            assert_eq!(err(empty), NOTHING, "{empty:?}");
        }
        for lone in ["*", "(", "Part >"] {
            assert_eq!(err(lone), NO_FILTER, "{lone:?}");
        }
        assert_eq!(err("."), "Expected identifier for a tag name");
        assert_eq!(err("#"), "Expected identifier for a name");
        assert_eq!(err("Probe & Other"), "Unexpected trailing character: '&'");
        assert_eq!(err("[Name]"), NO_OPERATOR);
        assert_eq!(err("[Name ~= \"Kid\"]"), NO_OPERATOR);
        assert_eq!(
            err("[Size = \"x\"]"),
            "Property Size of type Vector3 is not supported for comparison"
        );
    }

    #[test]
    fn filters_side_by_side_all_hold_and_combinators_step_up() {
        let query = parse("Part Part.Probe > Model >> #A, > Part").unwrap();
        assert_eq!(query.0.len(), 2);
        let first = &query.0[0];
        assert_eq!(first.subject, vec![Filter::Name("A".into())]);
        assert_eq!(
            first.ancestors,
            vec![
                (Combinator::Descendant, vec![Filter::Class("Model".into())]),
                (
                    Combinator::Child,
                    vec![
                        Filter::Class("Part".into()),
                        Filter::Class("Part".into()),
                        Filter::Tag("Probe".into())
                    ]
                ),
            ]
        );
        assert_eq!(query.0[1].anchor, Some(Combinator::Child));
        let property = parse("[$Level >= 3]").unwrap();
        assert_eq!(
            property.0[0].subject,
            vec![Filter::Property {
                name: "Level".into(),
                attribute: true,
                op: Op::Ge,
                value: Literal::Num(3.0)
            }]
        );
    }

    #[test]
    fn comparisons_only_hold_between_values_of_one_kind() {
        assert!(compare(&Value::Num(0.0), Op::Lt, &Literal::Num(1.0)));
        assert!(compare(&Value::Bool(true), Op::Eq, &Literal::Bool(true)));
        assert!(compare(
            &Value::Str("Kid".into()),
            Op::Eq,
            &Literal::Str("Kid".into())
        ));
        assert!(!compare(
            &Value::Str("1".into()),
            Op::Eq,
            &Literal::Num(1.0)
        ));
    }
}
