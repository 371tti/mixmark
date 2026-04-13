use std::fmt::Write;

use crate::engine::DomNode;

pub fn render_html<'src>(nodes: &[DomNode<'src>]) -> String {
    let mut out = String::with_capacity(1024);
    for node in nodes {
        render_node(node, &mut out);
    }
    out
}

fn render_node<'src>(node: &DomNode<'src>, out: &mut String) {
    match node {
        DomNode::Text(text) => escape_html_into(text, out),
        DomNode::Element(element) => {
            out.push('<');
            out.push_str(element.name);

            for (name, value) in &element.attrs {
                let _ = write!(out, " {name}=\"");
                escape_html_attr_into(value, out);
                out.push('"');
            }

            out.push('>');

            for child in &element.children {
                render_node(child, out);
            }

            let _ = write!(out, "</{}>", element.name);
        }
    }
}

fn escape_html_into(src: &str, out: &mut String) {
    for ch in src.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn escape_html_attr_into(src: &str, out: &mut String) {
    for ch in src.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}
