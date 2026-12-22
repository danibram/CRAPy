//! Purpose: Match parser nodes to the engine's function metrics.
//! Invariants: Nodes and metrics agree on function order and source ranges.
//! Verify: cargo test --locked --test measurement --test hints

mod bindings;
mod compat;
use crate::{FileReport, Function, Policy, ScopeEvidence, ScopePart, hints, rules, syntax};
use big_code_analysis::tree_sitter::{Node, Point};
use big_code_analysis::{Ast, FuncSpace, LANG, Metric, MetricsOptions, SpaceKind, get_from_ext};
use big_code_analysis_ast::{self as tags, Checker, Getter, Search};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

pub const ENGINE: &str = "big-code-analysis 2.6.0";

fn language(path: &Path) -> Option<LANG> {
    let ext = path.extension()?.to_str()?;
    get_from_ext(match ext {
        "mts" | "cts" => "ts",
        "pyw" => "py",
        _ => ext,
    })
}

pub fn supported(path: &Path) -> bool {
    language(path).is_some()
        && ![".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|suffix| path.to_string_lossy().ends_with(suffix))
}

pub(crate) fn project_file(path: &Path) -> bool {
    language(path).is_none() || supported(path)
}

struct SiblingOwner {
    end: usize,
    scope: Option<ScopePart>,
}

#[derive(Default)]
pub(crate) struct Index<'a> {
    pub(crate) functions: VecDeque<Node<'a>>,
    has_js_bindings: bool,
    owners: HashMap<usize, Option<ScopePart>>,
    owner_nodes: Vec<Node<'a>>,
    sibling_owners: HashMap<usize, Vec<SiblingOwner>>,
    pub boundaries: HashSet<usize>,
    pub calls: HashSet<usize>,
}

impl Index<'_> {
    pub(crate) fn enclosing_function(&self, site: Node) -> Option<(&str, Point)> {
        let mut ancestor = Some(site);
        while let Some(node) = ancestor {
            if let Some(Some(ScopePart::Function(name))) = self.owners.get(&node.id()) {
                return Some((name, node.start_position()));
            }
            ancestor = node.parent();
        }
        None
    }
}

fn declaration_owner(node: Node, code: &[u8], lang: LANG) -> Option<Option<ScopePart>> {
    let child_kind = match (lang, node.kind()) {
        (LANG::Php, "namespace_definition")
        | (LANG::Csharp, "file_scoped_namespace_declaration") => {
            let name = node.child_by_field_name("name");
            return Some(match name {
                Some(name) => Some(ScopePart::Container(
                    node.kind(),
                    name.utf8_text(code).ok()?.into(),
                )),
                None if lang == LANG::Php && node.child_by_field_name("body").is_some() => {
                    Some(ScopePart::Container(node.kind(), String::new()))
                }
                None => None,
            });
        }
        (LANG::Go, "package_clause") => "package_identifier",
        (LANG::Java, "package_declaration") => "identifier",
        (LANG::Kotlin, "package_header") => "qualified_identifier",
        (LANG::Perl, "package_statement") => "package_name",
        _ => return None,
    };
    let mut cursor = node.walk();
    let name = node.named_children(&mut cursor).find(|child| {
        child.kind() == child_kind || lang == LANG::Java && child.kind() == "scoped_identifier"
    });
    Some(name.and_then(|name| {
        Some(ScopePart::Container(
            node.kind(),
            name.utf8_text(code).ok()?.into(),
        ))
    }))
}

fn index<'a, C: Checker + Getter>(ast: &'a Ast) -> Index<'a> {
    let mut nodes = Index {
        has_js_bindings: matches!(
            ast.language(),
            LANG::Javascript | LANG::Mozjs | LANG::Typescript | LANG::Tsx
        ),
        ..Index::default()
    };
    ast.root_node().act_on_node(&mut |node, ancestors| {
        if C::promotes_to_func_space_with_code(node, ast.source(), ancestors) {
            match C::get_space_kind_with_code(node, ast.source(), ancestors) {
                SpaceKind::Function => {
                    nodes.functions.push_back(node.as_tree_sitter());
                    nodes.boundaries.insert(node.id());
                }
                SpaceKind::Unit | SpaceKind::Unknown => {}
                _ => {
                    let syntax_node = node.as_tree_sitter();
                    let kind = syntax_node.kind();
                    let owner = C::get_func_space_name(node, ast.source(), ancestors)
                        .filter(|name| !name.is_empty() && *name != "<anonymous>")
                        .map(|name| {
                            if ast.language() == LANG::Csharp
                                && matches!(
                                    kind,
                                    "class_declaration"
                                        | "struct_declaration"
                                        | "interface_declaration"
                                        | "record_declaration"
                                )
                            {
                                let mut cursor = syntax_node.walk();
                                let parameters = syntax_node
                                    .named_children(&mut cursor)
                                    .find(|child| child.kind() == "type_parameter_list");
                                let arity = parameters.map_or(0, |list| {
                                    list.named_children(&mut list.walk())
                                        .filter(|child| child.kind() == "type_parameter")
                                        .count()
                                });
                                ScopePart::Container(kind, format!("{name}`{arity}"))
                            } else {
                                ScopePart::Container(kind, name.into())
                            }
                        });
                    nodes.owners.insert(node.id(), owner);
                }
            }
        }
        let syntax_node = node.as_tree_sitter();
        let kind = syntax_node.kind();
        if let Some(owner) = declaration_owner(syntax_node, ast.source(), ast.language()) {
            if syntax_node.child_by_field_name("body").is_some() {
                nodes.owners.insert(node.id(), owner);
            } else if let Some(parent) = syntax_node.parent() {
                nodes
                    .sibling_owners
                    .entry(parent.id())
                    .or_default()
                    .push(SiblingOwner {
                        end: syntax_node.end_byte(),
                        scope: owner,
                    });
            }
        }
        if (nodes.owners.contains_key(&node.id())
            && !matches!(
                kind,
                "impl_item"
                    | "namespace_definition"
                    | "namespace_declaration"
                    | "package_statement"
                    | "internal_module"
                    | "module"
                    | "interface_declaration"
            )
            && !matches!(ast.language(), LANG::Ruby | LANG::Csharp))
            || matches!(kind, "mod_item" | "union_specifier")
            || nodes.has_js_bindings && matches!(kind, "variable_declarator" | "pair")
        {
            nodes.owner_nodes.push(syntax_node);
        }
        if C::is_call_with_code(node, ast.source(), ancestors) {
            nodes.calls.insert(node.id());
        }
    });
    for declarations in nodes.sibling_owners.values_mut() {
        declarations.sort_unstable_by_key(|declaration| declaration.end);
    }
    nodes
}

fn classify(ast: &Ast) -> Index<'_> {
    macro_rules! dispatch {
        ($($lang:ident => $tag:ident),+ $(,)?) => {
            match ast.language() {
                $(LANG::$lang => index::<tags::$tag>(ast),)+
            }
        };
    }
    dispatch! {
        Javascript => JavascriptCode, Mozjs => MozjsCode, Java => JavaCode, Go => GoCode,
        Kotlin => KotlinCode, Lua => LuaCode, Rust => RustCode, Tcl => TclCode, Irules => IrulesCode,
        C => CCode, Cpp => CppCode, Mozcpp => MozcppCode, Objc => ObjcCode,
        Csharp => CsharpCode, Elixir => ElixirCode, Python => PythonCode,
        Tsx => TsxCode, Typescript => TypescriptCode, Bash => BashCode,
        Ccomment => CcommentCode, Preproc => PreprocCode, Perl => PerlCode,
        Php => PhpCode, Ruby => RubyCode, Groovy => GroovyCode,
    }
}

fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

fn transparent_ancestor(node: Node, index: &Index<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return matches!(
            node.kind(),
            "program"
                | "source_file"
                | "source"
                | "module"
                | "translation_unit"
                | "compilation_unit"
                | "chunk"
        );
    };
    match node.kind() {
        "statement_block"
        | "block"
        | "compound_statement"
        | "class_body"
        | "field_declaration_list"
        | "declaration_list"
        | "interface_body"
        | "constructor_body"
        | "body_statement"
        | "enum_body"
        | "enum_class_body" => {
            let direct_body = parent.child_by_field_name("body") == Some(node)
                || matches!(
                    (parent.kind(), node.kind()),
                    ("class_declaration", "class_body" | "enum_class_body")
                ) && parent.child_by_field_name("body").is_none();
            direct_body
                && (index.boundaries.contains(&parent.id())
                    || index.owners.get(&parent.id()).is_some_and(Option::is_some)
                    || matches!(
                        parent.kind(),
                        "internal_module" | "module" | "mod_item" | "impl_item" | "union_specifier"
                    ))
        }
        "decorated_definition" | "template_declaration" => true,
        "export_statement"
        | "lexical_declaration"
        | "variable_declaration"
        | "expression_statement"
        | "parenthesized_expression"
        | "call_expression"
        | "arguments"
        | "return_statement" => index.has_js_bindings,
        _ => false,
    }
}

fn scope_evidence(node: Node, code: &str, index: &Index<'_>) -> ScopeEvidence {
    let mut parts = Vec::new();
    let mut complete = true;
    let mut child = None;
    for ancestor in std::iter::successors(Some(node), |node| node.parent()) {
        if let Some(declarations) = index.sibling_owners.get(&ancestor.id()) {
            let preceding =
                declarations.partition_point(|declaration| declaration.end <= node.start_byte());
            if let Some(last) = preceding.checked_sub(1) {
                if let Some(part) = &declarations[last].scope {
                    parts.push(part.clone());
                } else {
                    complete = false;
                }
            }
        }
        if collect_scope_parts(node, ancestor, code, index, &mut parts).is_none() {
            complete = false;
            if index.has_js_bindings
                && let Some(target) = bindings::target_for_function(ancestor, child, node, code)
            {
                parts.push(ScopePart::Container(
                    ancestor.kind(),
                    syntax::fingerprint(target, code),
                ));
            }
        }
        child = Some(ancestor);
    }
    parts.reverse();
    ScopeEvidence { parts, complete }
}

fn collect_scope_parts(
    node: Node,
    ancestor: Node,
    code: &str,
    index: &Index<'_>,
    scope: &mut Vec<ScopePart>,
) -> Option<()> {
    let qualifier = match ancestor.kind() {
        "mod_item" | "internal_module" => ancestor.child_by_field_name("name")?,
        "module" if ancestor.child_by_field_name("name").is_some() => {
            ancestor.child_by_field_name("name")?
        }
        "impl_item" => {
            if let Some(trait_name) = ancestor.child_by_field_name("trait") {
                scope.push(ScopePart::Container(
                    "impl_trait",
                    code.get(trait_name.byte_range())?.into(),
                ));
            }
            ancestor.child_by_field_name("type")?
        }
        "union_specifier" => ancestor.child_by_field_name("name")?,
        "variable_declarator" if index.has_js_bindings => ancestor
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier")?,
        "pair" if index.has_js_bindings => ancestor
            .child_by_field_name("key")
            .filter(|key| matches!(key.kind(), "property_identifier" | "string" | "number"))?,
        "object" if index.has_js_bindings => {
            let parent = ancestor.parent()?;
            if !matches!(parent.kind(), "variable_declarator" | "pair")
                || parent.child_by_field_name("value") != Some(ancestor)
            {
                return None;
            }
            scope.push(ScopePart::Container("object", String::new()));
            return Some(());
        }
        "method_declaration" if ancestor.child_by_field_name("receiver").is_some() => {
            if let Some(owner) = index.owners.get(&ancestor.id()) {
                scope.push(owner.as_ref()?.clone());
            }
            let receiver = ancestor.child_by_field_name("receiver")?;
            let mut ty = receiver.named_child(0)?.child_by_field_name("type")?;
            if ty.kind() == "pointer_type" {
                ty = ty.named_child(0)?;
            }
            if ty.kind() == "generic_type" {
                ty = ty.child_by_field_name("type")?;
            }
            if ty.kind() != "type_identifier" {
                return None;
            }
            ty
        }
        _ => {
            if let Some(owner) = index.owners.get(&ancestor.id()) {
                scope.push(owner.as_ref()?.clone());
            } else if ancestor != node && !transparent_ancestor(ancestor, index) {
                return None;
            }
            return Some(());
        }
    };
    scope.push(ScopePart::Container(
        ancestor.kind(),
        code.get(qualifier.byte_range())?.into(),
    ));
    Some(())
}

fn function(space: &FuncSpace, n: Node, code: &str, report: Option<&Index>) -> Function {
    let name = space
        .name
        .as_deref()
        .filter(|v| !v.is_empty() && *v != "<anonymous>")
        .or_else(|| {
            n.parent()?
                .child_by_field_name("name")
                .map(|node| &code[node.byte_range()])
        })
        .unwrap_or("<anonymous>");
    let base = Function {
        name: name.into(),
        line: space.start_line,
        end: space.end_line,
        span_columns: Some((n.start_position().column, n.end_position().column)),
        cognitive: space.metrics.cognitive.cognitive() as usize,
        ..Default::default()
    };
    let Some(nodes) = report else {
        return base;
    };
    let m = &space.metrics;
    Function {
        scope_evidence: scope_evidence(n, code, nodes),
        cyclomatic: m.cyclomatic.cyclomatic() as usize,
        cyclomatic_modified: m.cyclomatic.cyclomatic_modified() as usize,
        exits: m.nexits.nexits() as usize,
        parameters: m.nargs.own_args() as usize,
        maintainability: (!m.mi.is_empty())
            .then(|| m.mi.visual_studio())
            .filter(|v| v.is_finite()),
        halstead_volume: finite(m.halstead.volume()),
        halstead_effort: finite(m.halstead.effort()),
        halstead_difficulty: finite(m.halstead.difficulty()),
        ..base
    }
}

fn function_spaces(root: &FuncSpace) -> Vec<&FuncSpace> {
    let mut stack = vec![root];
    let mut functions = Vec::new();
    while let Some(space) = stack.pop() {
        stack.extend(space.spaces.iter().rev());
        if space.kind == SpaceKind::Function {
            functions.push(space);
        }
    }
    functions
}

fn same_range(space: &FuncSpace, node: Node) -> bool {
    let end = node.end_position();
    node.start_position().row + 1 == space.start_line
        && end.row + usize::from(end.column > 0) == space.end_line
}

pub(crate) fn measure_edit(
    hint: &hints::Hint,
    start: Point,
    code: &str,
) -> Option<hints::Measures> {
    let lang = language(Path::new(&hint.file))?;
    let (ast, _) = compat::parse(&hint.file, code, lang).ok()?;
    if ast.as_tree_sitter().root_node().has_error() {
        return None;
    }
    let nodes = classify(&ast);
    let raw = ast
        .metrics(MetricsOptions::default().with_only(&[Metric::Cognitive]))
        .ok()?;
    for (space, &node) in function_spaces(&raw).into_iter().zip(&nodes.functions) {
        if node.start_position() != start || !same_range(space, node) {
            continue;
        }
        let mut f = function(space, node, code, None);
        if f.name == hint.function {
            (f.nesting, f.code_lines) = syntax::shape(node, code, &nodes, lang.name());
            return Some((&f).into());
        }
    }
    None
}

fn flatten(
    space: &FuncSpace,
    nodes: &mut Index,
    code: &str,
    out: &mut Vec<Function>,
    language: &str,
) -> Result<(), String> {
    for space in function_spaces(space) {
        let line = space.start_line;
        let n = nodes
            .functions
            .get(out.len())
            .copied()
            .ok_or_else(|| format!("line {line}: missing function node"))?;
        if !same_range(space, n) {
            return Err(format!(
                "line {line}: engine and syntax tree disagree on function range"
            ));
        }
        let mut f = function(space, n, code, Some(nodes));
        nodes
            .owners
            .insert(n.id(), Some(ScopePart::Function(f.name.clone())));
        syntax::enrich(&mut f, n, code, nodes, language);
        out.push(f);
    }
    Ok(())
}

pub(crate) struct Source<'a> {
    pub path: &'a str,
    pub policy: Option<&'a Policy>,
}

pub(crate) struct ScannedFile {
    pub file: FileReport,
    pub hints: Vec<hints::Hint>,
    pub diagnostics: Vec<rules::Diagnostic>,
}

pub(crate) fn scan(source: &Source, code: &str) -> Result<ScannedFile, String> {
    let name = source.path;
    let lang = language(Path::new(name)).ok_or("Unsupported extension")?;
    let (ast, syntax_adaptations) = compat::parse(name, code, lang)?;
    let mut file = FileReport {
        path: name.to_string(),
        language: lang.name().into(),
        engine: ENGINE,
        grammar_version: lang.grammar_version(),
        syntax_adaptations,
        lines: code.lines().count(),
        imports: BTreeSet::new(),
        exports: false,
        cohesion: vec![],
        todo_comments: 0,
        functions: vec![],
        estimates: vec![],
        bca: None,
        objective_estimates: vec![],
    };
    let mut checks = rules::Checks::new(source.policy, &file.language);
    syntax::inspect(
        ast.as_tree_sitter().root_node(),
        code,
        &mut file,
        &mut checks,
    )?;
    let raw = ast
        .metrics(MetricsOptions::default())
        .map_err(|e| e.to_string())?;
    let mut nodes = classify(&ast);
    flatten(&raw, &mut nodes, code, &mut file.functions, &file.language)?;
    if nodes.functions.len() != file.functions.len() {
        return Err("Missing engine metrics for recognized functions".into());
    }
    let mut seen = HashSet::new();
    let mut ambiguous_owners = HashSet::new();
    for &owner in &nodes.owner_nodes {
        let evidence = scope_evidence(owner, code, &nodes);
        if evidence.complete && !seen.insert(evidence.parts.clone()) {
            ambiguous_owners.insert(evidence.parts);
        }
    }
    for function in &mut file.functions {
        function.ambiguous_owner = function.lexical_scope().is_some_and(|scope| {
            (1..=scope.len()).any(|end| ambiguous_owners.contains(&scope[..end]))
        });
    }
    file.bca = Some(raw);
    let hints = hints::collect(&file, code, &nodes, source.policy);
    let diagnostics = checks.finish(name, &nodes);
    Ok(ScannedFile {
        file,
        hints,
        diagnostics,
    })
}
