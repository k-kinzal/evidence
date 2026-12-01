//! Resolve a unique `XPath` node or CSS element to its markup in the source.

#[cfg(feature = "html")]
use std::borrow::Cow;
#[cfg(feature = "html")]
use std::cell::Cell;
use std::ops::Range;
#[cfg(feature = "html")]
use std::rc::Rc;

#[cfg(feature = "html")]
use lol_html::{ElementContentHandlers, HtmlRewriter, Settings, html_content::Element};
#[cfg(feature = "xml")]
use xml_adapters::{XmlDoc, XmlNode};
#[cfg(feature = "xml")]
use xpath_eval::{Document, EvaluationContext, Node, NodeKind, Value};

use crate::SelectError;

#[cfg(feature = "xml")]
pub(crate) fn xml(text: &str, query: &str) -> Result<Range<usize>, SelectError> {
    let document = roxmltree::Document::parse(text)
        .map_err(|e| SelectError::InvalidDocument("XML", e.to_string()))?;
    // The XPath adapter builds its tree recursively.
    if document
        .descendants()
        .any(|node| node.ancestors().nth(128).is_some())
    {
        return Err(SelectError::InvalidDocument(
            "XML",
            "nesting exceeds 128 levels".into(),
        ));
    }
    let invalid = |e: &dyn std::fmt::Display| SelectError::InvalidSelection("XPath", e.to_string());
    let expression = xpath_eval::parse(query).map_err(|e| invalid(&e))?;
    let xpath_document = XmlDoc::from_roxmltree(&document);
    let namespaces = |prefix: &str| {
        if prefix == "xml" {
            Some("http://www.w3.org/XML/1998/namespace".into())
        } else {
            document
                .root_element()
                .lookup_namespace_uri(Some(prefix))
                .map(str::to_owned)
        }
    };
    let mut context = EvaluationContext::new(xpath_document.root());
    context.namespaces = Some(&namespaces);
    let Value::NodeSet(nodes) =
        xpath_eval::evaluate(&expression, &context).map_err(|e| invalid(&e))?
    else {
        return Err(SelectError::InvalidSelection(
            "XPath",
            "expected a node set".into(),
        ));
    };
    match nodes.as_slice() {
        [] => Err(SelectError::NoMatch("XPath", query.into())),
        [node] => xml_range(&document, *node)
            .ok_or_else(|| SelectError::NoSourceRange("XPath", query.into())),
        _ => Err(SelectError::AmbiguousSelection("XPath", query.into())),
    }
}

#[cfg(feature = "xml")]
fn xml_range(document: &roxmltree::Document<'_>, node: XmlNode<'_>) -> Option<Range<usize>> {
    match node.kind() {
        NodeKind::Root => Some(0..document.input_text().len()),
        NodeKind::Namespace => None,
        NodeKind::Element => Some(xml_element(document, node)?.range()),
        NodeKind::Attribute => {
            let owner = xml_element(document, node.parent()?)?;
            let name = node.expanded_name()?;
            owner
                .attributes()
                .find(|attr| {
                    attr.name() == name.local_name
                        && attr.namespace() == name.namespace_uri.as_deref()
                })
                .map(|attr| attr.range())
        }
        _ => {
            let parent = node.parent()?;
            let index = parent.children().position(|child| child == node)?;
            let source_parent = if parent.kind() == NodeKind::Root {
                document.root()
            } else {
                xml_element(document, parent)?
            };
            let source = source_parent.children().nth(index)?;
            if source.is_text() && source_parent.is_element() {
                // roxmltree merges adjacent text and CDATA, but keeps the range
                // of only the first token. All tokens are consecutive with DTDs off.
                let end = if let Some(next) = source.next_sibling() {
                    next.range().start
                } else {
                    document.input_text()[..source_parent.range().end].rfind("</")?
                };
                Some(source.range().start..end)
            } else {
                Some(source.range())
            }
        }
    }
}

#[cfg(feature = "xml")]
fn xml_element<'a, 'input>(
    document: &'a roxmltree::Document<'input>,
    node: XmlNode<'_>,
) -> Option<roxmltree::Node<'a, 'input>> {
    let offset = node.position()?.offset;
    document
        .descendants()
        .find(|n| n.is_element() && n.range().start == offset)
}

#[cfg(feature = "html")]
pub(crate) fn html(text: &str, query: &str) -> Result<Range<usize>, SelectError> {
    let selector = query
        .parse::<lol_html::Selector>()
        .map_err(|e| SelectError::InvalidSelection("CSS", e.to_string()))?;
    let matches = Cell::new(0usize);
    let selected = Rc::new(Cell::new(None));
    let handlers = ElementContentHandlers::default().element(|element: &mut Element<'_, '_>| {
        matches.set(matches.get() + 1);
        if matches.get() == 1 {
            let start_tag = element.source_location().bytes();
            if element.can_have_content() {
                let selected = Rc::clone(&selected);
                element.on_end_tag(lol_html::end_tag!(move |tag| {
                    selected.set(Some(start_tag.start..tag.source_location().bytes().end));
                    Ok(())
                }))?;
            } else {
                selected.set(Some(start_tag));
            }
        }
        Ok(())
    });
    let settings = Settings::new().append_element_content_handler((Cow::Owned(selector), handlers));
    let mut rewriter = HtmlRewriter::new(settings, |_: &[u8]| {});
    rewriter
        .write(text.as_bytes())
        .and_then(|()| rewriter.end())
        .map_err(|e| SelectError::InvalidDocument("HTML", e.to_string()))?;
    match matches.get() {
        0 => Err(SelectError::NoMatch("CSS", query.into())),
        1 => selected
            .take()
            .ok_or_else(|| SelectError::NoSourceRange("CSS", query.into())),
        _ => Err(SelectError::AmbiguousSelection("CSS", query.into())),
    }
}
