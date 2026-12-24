//! A bounded, text-only codec for editable Mermaid flowcharts.
//! Unsupported syntax is rejected rather than imported with missing meaning.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const MAX_BYTES: usize = 256 * 1024;
const MAX_NODES: usize = 128;
const MAX_EDGES: usize = 256;
const MAX_LABEL: usize = 256;
const MAX_ID: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Direction {
    #[default]
    TopDown,
    BottomUp,
    LeftRight,
    RightLeft,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shape {
    #[default]
    Box,
    Rounded,
    Diamond,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    pub from: String,
    pub to: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Graph {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !matches!(
            id,
            "end" | "subgraph" | "direction" | "class" | "classDef" | "style"
                | "linkStyle" | "click" | "flowchart" | "graph" | "default"
                | "TB" | "TD" | "BT" | "LR" | "RL"
        )
}

fn decode_label(raw: &str) -> Result<String, &'static str> {
    let raw = raw.trim();
    let raw = if let Some(quoted) = raw.strip_prefix('"') {
        quoted.strip_suffix('"').ok_or("unclosed quoted label")?
    } else {
        raw
    };
    if raw.starts_with('`') && raw.ends_with('`') {
        return Err("Markdown labels are not supported");
    }
    if raw.contains('"') {
        return Err("use #quot; for a quotation mark inside a label");
    }
    let mut out = String::new();
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c == '#' {
            if let Some(i) = rest.bytes().take(9).position(|b| b == b';') {
                let (entity, tail) = (&rest[..i], &rest[i + 1..]);
                let decoded = match entity {
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "nbsp" => Some('\u{a0}'),
                    n if n.bytes().all(|b| b.is_ascii_digit()) => {
                        n.parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    if ch.is_control() && !matches!(ch, '\n' | '\t') {
                        return Err("unsupported control character in label");
                    }
                    out.push(ch);
                    if out.len() > MAX_LABEL * 4 {
                        return Err("label exceeds 256 characters");
                    }
                    rest = tail;
                    continue;
                }
            }
        }
        if c.is_control() && c != '\t' {
            return Err("unsupported control character in label");
        }
        out.push(c);
        if out.len() > MAX_LABEL * 4 {
            return Err("label exceeds 256 characters");
        }
    }
    if out.chars().count() > MAX_LABEL {
        return Err("label exceeds 256 characters");
    }
    Ok(out)
}

struct Line<'a> {
    source: &'a str,
    rest: &'a str,
    number: usize,
}

impl<'a> Line<'a> {
    fn err(&self, message: &str) -> String {
        let prefix = &self.source[..self.source.len() - self.rest.len()];
        format!("Line {}, column {}: {message}", self.number, prefix.chars().count() + 1)
    }

    fn eat(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    // Only structural delimiters outside balanced quotes end a label.
    fn label_until(&mut self, end: &str) -> Result<String, String> {
        let mut quoted = false;
        for (i, ch) in self.rest.char_indices() {
            if !quoted && self.rest[i..].starts_with(end) {
                let label = decode_label(&self.rest[..i]).map_err(|e| self.err(e))?;
                self.rest = &self.rest[i + end.len()..];
                return Ok(label);
            }
            if ch == '"' {
                quoted = !quoted;
            } else if !quoted && matches!(end, "]" | ")" | "}") && "[]{}()".contains(ch) {
                return Err(self.err("unsupported shape or unquoted delimiter in label"));
            }
        }
        Err(self.err("unclosed label or arrow"))
    }

    fn node(&mut self) -> Result<(&'a str, Option<(Shape, String)>), String> {
        self.space();
        let size = self.rest.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
        let id = &self.rest[..size];
        if !valid_id(id) {
            return Err(self.err("expected a node ID (letters, digits, or underscores); directives and subgraphs are not supported"));
        }
        self.rest = &self.rest[size..];
        self.space();
        let explicit = if self.eat("[") {
            Some((Shape::Box, self.label_until("]")?))
        } else if self.eat("(") {
            Some((Shape::Rounded, self.label_until(")")?))
        } else if self.eat("{") {
            Some((Shape::Diamond, self.label_until("}")?))
        } else {
            None
        };
        Ok((id, explicit))
    }

    fn arrow(&mut self) -> Result<String, String> {
        let label = if self.eat("-->") {
            self.space();
            if self.eat("|") {
                self.label_until("|")?
            } else {
                String::new()
            }
        } else if self.eat("--") && self.rest.starts_with(char::is_whitespace) {
            // Require separation for this spelling so open or extended links
            // cannot be silently swallowed as edge-label text.
            let label = self.label_until("-->")?;
            if label.is_empty() || label.contains("---") || label.ends_with("--") {
                return Err(self.err("expected a label between -- and -->"));
            }
            label
        } else {
            return Err(self.err("expected --> (other links and styling are not supported)"));
        };
        self.space();
        Ok(label)
    }
}

fn save_node(
    graph: &mut Graph,
    indexes: &mut BTreeMap<String, usize>,
    id: &str,
    explicit: Option<(Shape, String)>,
) -> Result<(), &'static str> {
    if let Some(&index) = indexes.get(id) {
        if let Some((shape, label)) = explicit {
            graph.nodes[index].shape = shape;
            graph.nodes[index].label = label;
        }
    } else {
        if graph.nodes.len() >= MAX_NODES {
            return Err("flowchart exceeds 128 nodes");
        }
        let (shape, label) = explicit.unwrap_or_else(|| (Shape::Box, id.to_owned()));
        indexes.insert(id.to_owned(), graph.nodes.len());
        graph.nodes.push(Node { id: id.into(), shape, label });
    }
    Ok(())
}

pub(crate) fn parse(text: &str) -> Result<Graph, String> {
    if text.len() > MAX_BYTES {
        return Err("Mermaid input exceeds 256 KiB".into());
    }
    let mut graph = Graph::default();
    let mut indexes = BTreeMap::new();
    let mut has_header = false;
    let mut fenced = false;
    let mut closed = false;
    let text = text.trim_start_matches('\u{feff}');
    for (number, source) in text.lines().enumerate() {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut line = Line { source, rest: source.trim_start(), number: number + 1 };
        if closed {
            return Err(line.err("unexpected content after closing Mermaid fence"));
        }
        if trimmed == "```mermaid" && !has_header && !fenced {
            fenced = true;
            continue;
        }
        if trimmed == "```" && fenced {
            closed = true;
            continue;
        }
        if trimmed.starts_with("%%{") {
            return Err(line.err("Mermaid directives are not supported"));
        }
        if trimmed.starts_with("%%") {
            continue;
        }
        if !has_header {
            if matches!(trimmed, "flowchart" | "graph") {
                has_header = true;
                continue;
            }
            let Some((header, after_header)) = line.rest.split_once(char::is_whitespace) else {
                return Err(line.err("expected a flowchart header such as flowchart TD"));
            };
            if !matches!(header, "flowchart" | "graph") {
                return Err(line.err("only Mermaid flowcharts are supported"));
            }
            line.rest = after_header;
            line.space();
            let len = line.rest.bytes().take_while(|c| c.is_ascii_alphabetic()).count();
            graph.direction = match &line.rest[..len] {
                "TD" | "TB" => Direction::TopDown,
                "BT" => Direction::BottomUp,
                "LR" => Direction::LeftRight,
                "RL" => Direction::RightLeft,
                _ => return Err(line.err("expected a direction: TD, TB, BT, LR, or RL")),
            };
            line.rest = &line.rest[len..];
            line.space();
            has_header = true;
            if line.rest.is_empty() {
                continue;
            }
            if !line.eat(";") {
                return Err(line.err("expected a newline or semicolon after the direction"));
            }
        }
        line.space();
        while !line.rest.is_empty() {
            if line.eat(";") {
                line.space();
                continue;
            }
            let (mut from, explicit) = line.node()?;
            save_node(&mut graph, &mut indexes, from, explicit).map_err(|e| line.err(e))?;
            loop {
                line.space();
                if line.rest.is_empty() || line.eat(";") {
                    break;
                }
                let label = line.arrow()?;
                let (to, explicit) = line.node()?;
                save_node(&mut graph, &mut indexes, to, explicit).map_err(|e| line.err(e))?;
                if graph.edges.len() >= MAX_EDGES {
                    return Err(line.err("flowchart exceeds 256 connections"));
                }
                graph.edges.push(Edge { from: from.into(), to: to.into(), label });
                from = to;
            }
            line.space();
        }
    }
    if !has_header {
        return Err("Line 1: expected a Mermaid flowchart header".into());
    }
    if fenced && !closed {
        return Err("Mermaid code fence is not closed".into());
    }
    Ok(graph)
}

// Use Mermaid's decimal entities for punctuation that can alter grammar,
// introduce HTML markup, or interact with Mermaid's own entity preprocessing.
fn write_label(out: &mut String, label: &str) {
    for ch in label.chars() {
        if ch.is_alphanumeric() || matches!(ch, ' ' | '.' | ',' | '!' | '?' | '-' | '_' | ':') {
            out.push(ch);
        } else {
            let ch = if ch.is_control() && !matches!(ch, '\n' | '\t') { '\u{fffd}' } else { ch };
            let _ = write!(out, "#{};", ch as u32);
        }
    }
}

pub(crate) fn write(graph: &Graph) -> String {
    let direction = match graph.direction {
        Direction::TopDown => "TD",
        Direction::BottomUp => "BT",
        Direction::LeftRight => "LR",
        Direction::RightLeft => "RL",
    };
    let mut out = format!("flowchart {direction}\n");
    let mut used: BTreeSet<_> = graph.nodes.iter().filter(|n| valid_id(&n.id)).map(|n| n.id.clone()).collect();
    let mut ids = BTreeMap::new();
    let mut serial = 1;
    for node in &graph.nodes {
        let id = if valid_id(&node.id) {
            node.id.clone()
        } else {
            loop {
                let id = format!("N{serial}");
                serial += 1;
                if used.insert(id.clone()) {
                    break id;
                }
            }
        };
        let (open, close) = match node.shape {
            Shape::Box => ('[', ']'),
            Shape::Rounded => ('(', ')'),
            Shape::Diamond => ('{', '}'),
        };
        let _ = write!(out, "    {id}{open}\"");
        write_label(&mut out, &node.label);
        let _ = writeln!(out, "\"{close}");
        ids.insert(&node.id, id);
    }
    for edge in &graph.edges {
        if let (Some(from), Some(to)) = (ids.get(&edge.from), ids.get(&edge.to)) {
            let _ = write!(out, "    {from} -->");
            if !edge.label.is_empty() {
                out.push_str("|\"");
                write_label(&mut out, &edge.label);
                out.push_str("\"|");
            }
            let _ = writeln!(out, " {to}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_branch_chain_and_later_explicit_declaration() {
        let graph = parse(r#"```mermaid
flowchart LR
  %% Produce UI from native objects
  A[Start] --> B{Ready?} -->|Yes| C
  B -- No --> A
  C("Done (finally)")
```"#).unwrap();
        assert_eq!(graph.direction, Direction::LeftRight);
        assert_eq!(graph.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert_eq!(graph.nodes[2].label, "Done (finally)");
        assert_eq!(graph.nodes[2].shape, Shape::Rounded);
        assert_eq!(graph.edges[1].label, "Yes");
        assert_eq!(graph.edges[2].label, "No");
        assert_eq!(parse(&write(&graph)).unwrap(), graph);
    }

    #[test]
    fn supports_same_line_graph_and_empty_explicit_labels() {
        assert_eq!(parse("flowchart\nA --> B").unwrap().direction, Direction::TopDown);
        let graph = parse("graph BT; A[\"\"]; B; A-->B;").unwrap();
        assert_eq!(graph.direction, Direction::BottomUp);
        assert_eq!(graph.nodes[0].label, "");
        assert_eq!(graph.nodes[1].label, "B");
        assert_eq!(graph.edges.len(), 1);
    }

    #[test]
    fn safely_encodes_syntax_and_multiline_unicode_labels() {
        let mut graph = parse("flowchart TD\n  A --> N1").unwrap();
        graph.nodes[0].id = "A; click N1".into();
        graph.nodes[0].label = "日本語 | \" ] #35; <a href=x>\n```".into();
        graph.edges[0].from = graph.nodes[0].id.clone();
        graph.edges[0].label = "x | y\n<svg>".into();
        let result = write(&graph);
        assert!(!result.contains("click"));
        assert!(!result.contains("<"));
        let decoded = parse(&result).unwrap();
        assert_eq!(decoded.nodes[0].id, "N2");
        assert_eq!(decoded.nodes[0].label, graph.nodes[0].label);
        assert_eq!(decoded.edges[0].label, graph.edges[0].label);
    }

    #[test]
    fn reports_unsupported_and_invalid_input_at_the_source_line() {
        for statement in [
            "A --- B", "A -.-> B", "A ==> B", "A --> B & C", "A---oB", "A---xB", "A -- Yes ----> B",
            "A((circle))", "A[[subroutine]]", "A[unterminated",
            "click A \"https://example.com\"", "subgraph Group", "%%{init:{}}%%",
        ] {
            let error = parse(&format!("flowchart TD\n  {statement}")).unwrap_err();
            assert!(error.starts_with("Line 2, column "), "{error}");
        }
        assert!(parse("classDiagram\n  class A").is_err());
    }

    #[test]
    fn enforces_input_and_object_budgets() {
        assert!(parse(&" ".repeat(MAX_BYTES + 1)).is_err());
        assert!(parse(&format!("flowchart TD\n A[{}]", "é".repeat(MAX_LABEL + 1))).is_err());
        let mut chart = "flowchart TD\n".to_string();
        for index in 0..MAX_NODES {
            writeln!(chart, "N{index}").unwrap();
        }
        assert_eq!(parse(&chart).unwrap().nodes.len(), MAX_NODES);
        let edges = format!("flowchart LR\n{}", "A --> B\n".repeat(MAX_EDGES + 1));
        assert!(parse(&edges).unwrap_err().contains("exceeds 256 connections"));
        chart.push_str("Overflow");
        assert!(parse(&chart).unwrap_err().contains("exceeds 128 nodes"));
    }
}
