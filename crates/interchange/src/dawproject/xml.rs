//! A small, capped XML tree for `project.xml`.
//!
//! The document is read once into a flat arena of elements (names interned, children linked by
//! index), so a hostile file is bounded by the element and depth limits and the tree can be
//! queried by name without a deserialiser. Only elements and attributes are kept: text,
//! comments, processing instructions, namespaces and the document type are skipped (entities are
//! never expanded, so there is nothing to blow up).

use crate::{Error, Result, bad};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::BTreeMap;

const NONE: u32 = u32::MAX;
/// Attributes kept per element.
const MAX_ATTRS: usize = 32;
/// Characters kept of one attribute value.
const MAX_VALUE: usize = 4096;

#[derive(Debug)]
struct Node {
    name: u16,
    first: u32,
    last: u32,
    next: u32,
    attrs: Vec<(u16, String)>,
}

/// A parsed document.
#[derive(Debug)]
pub(crate) struct Xml {
    names: Vec<String>,
    nodes: Vec<Node>,
}

/// A reference to one element of an [`Xml`] document.
#[derive(Clone, Copy)]
pub(crate) struct El<'a> {
    xml: &'a Xml,
    id: u32,
}

#[derive(Default)]
struct Names {
    list: Vec<String>,
    index: BTreeMap<String, u16>,
}

impl Names {
    fn intern(&mut self, s: &str) -> Result<u16> {
        if let Some(i) = self.index.get(s) {
            return Ok(*i);
        }
        let i = u16::try_from(self.list.len())
            .map_err(|_| Error::TooLarge("distinct XML names".into()))?;
        self.list.push(s.to_owned());
        self.index.insert(s.to_owned(), i);
        Ok(i)
    }
}

impl Xml {
    /// Parses a document of at most `max_elements` elements nested at most `max_depth` deep.
    pub(crate) fn parse(bytes: &[u8], max_elements: usize, max_depth: usize) -> Result<Xml> {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let mut reader = Reader::from_reader(bytes);
        let mut buf = Vec::new();
        let mut names = Names::default();
        let doc = names.intern("")?;
        let mut nodes = vec![Node {
            name: doc,
            first: NONE,
            last: NONE,
            next: NONE,
            attrs: Vec::new(),
        }];
        let mut stack: Vec<u32> = vec![0];
        let xml_err = |e: &dyn std::fmt::Display| Error::Format(format!("XML: {e}"));
        loop {
            buf.clear();
            match reader.read_event_into(&mut buf).map_err(|e| xml_err(&e))? {
                Event::Start(e) => open(
                    &mut nodes,
                    &mut stack,
                    &mut names,
                    &e,
                    max_elements,
                    max_depth,
                )?,
                Event::Empty(e) => {
                    open(
                        &mut nodes,
                        &mut stack,
                        &mut names,
                        &e,
                        max_elements,
                        max_depth,
                    )?;
                    stack.pop();
                }
                Event::End(_) => {
                    if stack.len() <= 1 {
                        return bad("XML: an end tag without a start");
                    }
                    stack.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if stack.len() != 1 {
            return bad("XML: the document ends inside an element");
        }
        if nodes[0].first == NONE {
            return bad("XML: the document is empty");
        }
        Ok(Xml {
            names: names.list,
            nodes,
        })
    }

    /// The root element.
    pub(crate) fn root(&self) -> El<'_> {
        El {
            xml: self,
            id: self.nodes[0].first,
        }
    }

    /// The element at `index` of the document order (`0..len()`).
    pub(crate) fn element(&self, index: usize) -> El<'_> {
        El {
            xml: self,
            id: (index + 1) as u32,
        }
    }

    fn name_id(&self, name: &str) -> Option<u16> {
        self.names
            .iter()
            .position(|n| n == name)
            .and_then(|i| u16::try_from(i).ok())
    }

    /// Elements in the document (the document node not counted).
    pub(crate) fn len(&self) -> usize {
        self.nodes.len() - 1
    }
}

fn open(
    nodes: &mut Vec<Node>,
    stack: &mut Vec<u32>,
    names: &mut Names,
    e: &BytesStart<'_>,
    max_elements: usize,
    max_depth: usize,
) -> Result<()> {
    if nodes.len() > max_elements {
        return Err(Error::TooLarge(format!(
            "more than {max_elements} XML elements"
        )));
    }
    if stack.len() > max_depth {
        return Err(Error::TooLarge(format!(
            "XML elements nested more than {max_depth} deep"
        )));
    }
    let bad_xml = |e: &dyn std::fmt::Display| Error::Format(format!("XML: {e}"));
    let local = e.local_name().into_inner().to_owned();
    let name = names.intern(&local)?;
    let mut attrs = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(|e| bad_xml(&e))?;
        if attrs.len() >= MAX_ATTRS {
            break;
        }
        let key = a.key.local_name().into_inner().to_owned();
        let k = names.intern(&key)?;
        let v = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| bad_xml(&e))?;
        attrs.push((k, v.chars().take(MAX_VALUE).collect::<String>()));
    }
    let id = u32::try_from(nodes.len()).map_err(|_| Error::TooLarge("XML elements".into()))?;
    nodes.push(Node {
        name,
        first: NONE,
        last: NONE,
        next: NONE,
        attrs,
    });
    let parent = stack.last().copied().unwrap_or(0) as usize;
    let last = nodes[parent].last;
    if last == NONE {
        nodes[parent].first = id;
    } else {
        nodes[last as usize].next = id;
    }
    nodes[parent].last = id;
    stack.push(id);
    Ok(())
}

impl<'a> El<'a> {
    fn node(&self) -> &'a Node {
        &self.xml.nodes[self.id as usize]
    }

    /// The element name without a namespace prefix.
    pub(crate) fn name(&self) -> &'a str {
        &self.xml.names[usize::from(self.node().name)]
    }

    /// An attribute value.
    pub(crate) fn attr(&self, name: &str) -> Option<&'a str> {
        let id = self.xml.name_id(name)?;
        self.node()
            .attrs
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, v)| v.as_str())
    }

    /// An attribute as a finite number.
    pub(crate) fn num(&self, name: &str) -> Option<f64> {
        self.attr(name)?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    }

    /// An attribute as a boolean (`true` or `false`, in any case).
    pub(crate) fn flag(&self, name: &str) -> Option<bool> {
        let v = self.attr(name)?.trim();
        if v.eq_ignore_ascii_case("true") || v == "1" {
            Some(true)
        } else if v.eq_ignore_ascii_case("false") || v == "0" {
            Some(false)
        } else {
            None
        }
    }

    /// The child elements in document order.
    pub(crate) fn children(&self) -> Children<'a> {
        Children {
            xml: self.xml,
            next: self.node().first,
        }
    }

    /// The first child with this name.
    pub(crate) fn child(&self, name: &str) -> Option<El<'a>> {
        self.children().find(|c| c.name() == name)
    }

    /// The children with this name.
    pub(crate) fn all<'n>(&self, name: &'n str) -> impl Iterator<Item = El<'a>> + use<'a, 'n> {
        self.children().filter(move |c| c.name() == name)
    }
}

/// The children of an element, in document order.
pub(crate) struct Children<'a> {
    xml: &'a Xml,
    next: u32,
}

impl<'a> Iterator for Children<'a> {
    type Item = El<'a>;

    fn next(&mut self) -> Option<El<'a>> {
        if self.next == NONE {
            return None;
        }
        let el = El {
            xml: self.xml,
            id: self.next,
        };
        self.next = self.xml.nodes[self.next as usize].next;
        Some(el)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_and_attributes_read() {
        let x = Xml::parse(
            br#"<?xml version="1.0"?><a x="1" y='t'><b/><c z="2.5"><b/></c><!-- c --></a>"#,
            100,
            10,
        )
        .unwrap();
        let a = x.root();
        assert_eq!(a.name(), "a");
        assert_eq!(a.num("x"), Some(1.0));
        assert_eq!(a.attr("y"), Some("t"));
        assert_eq!(a.all("b").count(), 1);
        assert_eq!(a.child("c").unwrap().num("z"), Some(2.5));
        assert_eq!(x.len(), 4);
    }

    #[test]
    fn limits_and_damage_are_errors() {
        assert!(matches!(
            Xml::parse(b"<a><b/><b/><b/></a>", 3, 10),
            Err(Error::TooLarge(_))
        ));
        assert!(matches!(
            Xml::parse(b"<a><a><a><a/></a></a></a>", 100, 2),
            Err(Error::TooLarge(_))
        ));
        for bad in ["", "<a>", "</a>", "<a></b>", "<a x=1/>", "text"] {
            assert!(Xml::parse(bad.as_bytes(), 100, 10).is_err(), "{bad}");
        }
    }

    #[test]
    fn nan_and_infinity_are_not_numbers() {
        let x = Xml::parse(br#"<a n="NaN" i="inf" ok="1e3"/>"#, 10, 10).unwrap();
        let a = x.root();
        assert_eq!(
            (a.num("n"), a.num("i"), a.num("ok")),
            (None, None, Some(1000.0))
        );
    }
}
