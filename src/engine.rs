//! Purpose: Match parser nodes to the engine's function metrics.
//! Invariants: Nodes and metrics agree on function order and source ranges.
//! Verify: cargo test --locked --test measurement --test hints

mod bindings;
mod compat;
use crate::{FileReport, Function, Policy, ScopeEvidence, ScopePart, hints, syntax};
use big_code_analysis::tree_sitter::{Node, Point};
use big_code_analysis::{Ast, FuncSpace, LANG, Metric, MetricsOptions, SpaceKind, get_from_ext};
use big_code_analysis_ast::{self as tags, Checker, Getter, Search};
pub(crate) use compat::Erased;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque, hash_map::Entry};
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
    properties: bindings::Properties<'a>,
    qualifiers: HashMap<usize, blake3::Hash>,
    binding_fingerprints: HashMap<usize, String>,
    owners: HashMap<usize, Option<ScopePart>>,
    owner_nodes: Vec<Node<'a>>,
    sibling_owners: HashMap<usize, Vec<SiblingOwner>>,
    pub boundaries: HashSet<usize>,
    pub calls: HashSet<usize>,
    pub(crate) erased: Erased,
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

fn classify(ast: &Ast, erased: Erased) -> Index<'_> {
    macro_rules! dispatch {
        ($($lang:ident => $tag:ident),+ $(,)?) => {
            match ast.language() {
                $(LANG::$lang => index::<tags::$tag>(ast),)+
            }
        };
    }
    let mut nodes = dispatch! {
        Javascript => JavascriptCode, Mozjs => MozjsCode, Java => JavaCode, Go => GoCode,
        Kotlin => KotlinCode, Lua => LuaCode, Rust => RustCode, Tcl => TclCode, Irules => IrulesCode,
        C => CCode, Cpp => CppCode, Mozcpp => MozcppCode, Objc => ObjcCode,
        Csharp => CsharpCode, Elixir => ElixirCode, Python => PythonCode,
        Tsx => TsxCode, Typescript => TypescriptCode, Bash => BashCode,
        Ccomment => CcommentCode, Preproc => PreprocCode, Perl => PerlCode,
        Php => PhpCode, Ruby => RubyCode, Groovy => GroovyCode,
    };
    nodes.erased = erased;
    nodes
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

#[derive(Default)]
struct OwnerKey {
    path: blake3::Hasher,
}

impl OwnerKey {
    fn container(&mut self, kind: &str, name: &str) {
        self.path.update(b"C");
        hash_field(&mut self.path, kind);
        hash_field(&mut self.path, name);
    }
}

enum Scope<'a> {
    Function(&'a mut Vec<ScopePart>),
    Owner(&'a mut OwnerKey),
}

impl Scope<'_> {
    fn preceding_owner(&mut self, declarations: &[SiblingOwner]) -> bool {
        let Some(last) = declarations.last() else {
            return true;
        };
        let Some(part) = &last.scope else {
            return false;
        };
        self.part(part);
        true
    }

    fn part(&mut self, part: &ScopePart) {
        match (self, part) {
            (Self::Function(parts), _) => parts.push(part.clone()),
            (Self::Owner(hash), ScopePart::Function(name)) => {
                hash.path.update(b"F");
                hash_field(&mut hash.path, name);
            }
            (scope, ScopePart::Container(kind, name)) => scope.container(kind, name),
        }
    }

    fn container(&mut self, kind: &'static str, name: &str) {
        match self {
            Self::Function(parts) => parts.push(ScopePart::Container(kind, name.into())),
            Self::Owner(hash) => hash.container(kind, name),
        }
    }

    fn member(&mut self, key: bindings::MemberKey) {
        match key {
            bindings::MemberKey::Property(key) => self.container("static_property", &key.to_hex()),
            bindings::MemberKey::Prototype => self.container("prototype", ""),
        }
    }

    fn indexed_owner(
        &mut self,
        node: Node,
        owner: &ScopePart,
        qualifiers: &mut HashMap<usize, blake3::Hash>,
    ) {
        match owner {
            // Braced declarations must match the same names read by preceding_owner.
            ScopePart::Container("namespace_definition" | "package_statement", _)
            | ScopePart::Function(_) => self.part(owner),
            ScopePart::Container(kind, name) => self.named_qualifier(kind, node, name, qualifiers),
        }
    }

    fn qualifier(
        &mut self,
        kind: &'static str,
        node: Node,
        code: &str,
        index: &mut Index,
    ) -> Option<()> {
        let name = code.get(node.byte_range())?;
        self.named_qualifier(kind, node, name, &mut index.qualifiers);
        Some(())
    }

    fn named_qualifier(
        &mut self,
        kind: &'static str,
        node: Node,
        name: &str,
        qualifiers: &mut HashMap<usize, blake3::Hash>,
    ) {
        // Sibling properties share the same ancestor nodes throughout the scan.
        // Keep literal names shorter than the hex digests so the two cannot collide.
        if name.len() < blake3::OUT_LEN * 2 {
            self.container(kind, name);
        } else {
            let digest = match qualifiers.entry(node.id()) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(blake3::hash(name.as_bytes())),
            };
            self.container(kind, &digest.to_hex());
        }
    }
}

fn hash_field(hash: &mut blake3::Hasher, value: &str) {
    hash.update(&value.len().to_le_bytes());
    hash.update(value.as_bytes());
}

fn function_scope<'a>(node: Node<'a>, code: &str, index: &mut Index<'a>) -> ScopeEvidence {
    let mut parts = Vec::new();
    let complete = scope_evidence(node, code, index, Scope::Function(&mut parts));
    parts.reverse();
    ScopeEvidence { parts, complete }
}

impl Index<'_> {
    fn binding_fingerprint(&mut self, target: Node, code: &str) -> String {
        // Several methods can fall back to the same unresolved pattern.
        match self.binding_fingerprints.entry(target.id()) {
            Entry::Occupied(entry) => entry.get().clone(),
            Entry::Vacant(entry) => entry
                .insert(syntax::fingerprint_tree(target, code, None, &self.erased))
                .clone(),
        }
    }
}

fn scope_evidence<'a>(
    node: Node<'a>,
    code: &str,
    index: &mut Index<'a>,
    mut scope: Scope<'_>,
) -> bool {
    let mut complete = true;
    let mut child = None;
    for ancestor in std::iter::successors(Some(node), |node| node.parent()) {
        if let Some(declarations) = index.sibling_owners.get(&ancestor.id()) {
            let preceding =
                declarations.partition_point(|declaration| declaration.end <= node.start_byte());
            complete &= scope.preceding_owner(&declarations[..preceding]);
        }
        if collect_scope_parts(node, ancestor, code, index, &mut scope).is_none() {
            let Scope::Function(parts) = &mut scope else {
                return false;
            };
            complete = false;
            if index.has_js_bindings
                && let Some(target) = bindings::target_for_function(
                    &mut index.properties,
                    ancestor,
                    child,
                    node,
                    code,
                )
            {
                parts.push(ScopePart::Container(
                    ancestor.kind(),
                    index.binding_fingerprint(target, code),
                ));
            }
        }
        child = Some(ancestor);
    }
    complete
}

fn receiver_type(ancestor: Node) -> Option<Node> {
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
    Some(ty)
}

fn collect_scope_parts(
    node: Node,
    ancestor: Node,
    code: &str,
    index: &mut Index<'_>,
    scope: &mut Scope<'_>,
) -> Option<()> {
    if index.has_js_bindings
        && ancestor.kind() == "pair"
        && let Some(key) = index.properties.member_key(ancestor, code)
    {
        scope.member(key);
        return Some(());
    }
    let qualifier = match ancestor.kind() {
        "mod_item" | "internal_module" => ancestor.child_by_field_name("name")?,
        "module" if ancestor.child_by_field_name("name").is_some() => {
            ancestor.child_by_field_name("name")?
        }
        "impl_item" => {
            if let Some(trait_name) = ancestor.child_by_field_name("trait") {
                scope.qualifier("impl_trait", trait_name, code, index)?;
            }
            ancestor.child_by_field_name("type")?
        }
        "union_specifier" => ancestor.child_by_field_name("name")?,
        "variable_declarator" if index.has_js_bindings => ancestor
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier")?,
        // Preserve the spelling of unsupported literals. Dynamic expressions stay unresolved.
        "pair" if index.has_js_bindings => ancestor
            .child_by_field_name("key")
            .filter(|key| matches!(key.kind(), "property_identifier" | "string" | "number"))?,
        "object" if index.has_js_bindings => {
            index.properties.index_object(ancestor, code);
            let parent = ancestor.parent()?;
            if !matches!(parent.kind(), "variable_declarator" | "pair")
                || parent.child_by_field_name("value") != Some(ancestor)
            {
                return None;
            }
            scope.container("object", "");
            return Some(());
        }
        "method_declaration" if ancestor.child_by_field_name("receiver").is_some() => {
            if let Some(owner) = index.owners.get(&ancestor.id()) {
                scope.part(owner.as_ref()?);
            }
            receiver_type(ancestor)?
        }
        _ => return collect_owner(node, ancestor, index, scope),
    };
    scope.qualifier(ancestor.kind(), qualifier, code, index)
}

fn collect_owner(
    node: Node,
    ancestor: Node,
    index: &mut Index,
    scope: &mut Scope<'_>,
) -> Option<()> {
    if let Some(owner) = index.owners.get(&ancestor.id()) {
        scope.indexed_owner(ancestor, owner.as_ref()?, &mut index.qualifiers);
    } else if ancestor != node && !transparent_ancestor(ancestor, index) {
        return None;
    }
    if index.has_js_bindings && ancestor.kind() == "method_definition" {
        // The kind precedes the method name in each child's outer-to-inner scope.
        scope.container(crate::METHOD_KIND, &bindings::method_kind(ancestor));
    }
    Some(())
}

struct AmbiguousOwners(HashSet<blake3::Hash>);

impl AmbiguousOwners {
    fn collect(nodes: &mut Index<'_>, code: &str) -> Self {
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        let mut hash = OwnerKey::default();
        for owner in std::mem::take(&mut nodes.owner_nodes) {
            // Each object counts its own static keys. Unsupported literals still use the full path.
            if nodes.has_js_bindings
                && owner.kind() == "pair"
                && nodes.properties.member_key(owner, code).is_some()
            {
                continue;
            }
            hash.path.reset();
            if scope_evidence(owner, code, nodes, Scope::Owner(&mut hash)) {
                let key = hash.path.finalize();
                if !seen.insert(key) {
                    duplicates.insert(key);
                }
            }
        }
        Self(duplicates)
    }

    fn contains(&self, scope: &[ScopePart]) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let mut hash = OwnerKey::default();
        // The owner walk visits the innermost scope first.
        for part in scope.iter().rev() {
            Scope::Owner(&mut hash).part(part);
        }
        self.0.contains(&hash.path.finalize())
    }
}

fn function(
    space: &FuncSpace,
    n: Node,
    code: &str,
    nodes: &Index,
    scope: Option<ScopeEvidence>,
) -> Function {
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
    let name = if nodes.has_js_bindings
        && n.kind() == "method_definition"
        && let Some(method) = bindings::method_name(n, code)
    {
        method
    } else {
        name.into()
    };
    let base = Function {
        name,
        line: space.start_line,
        end: space.end_line,
        span_columns: Some((n.start_position().column, n.end_position().column)),
        cognitive: space.metrics.cognitive.cognitive() as usize,
        ..Default::default()
    };
    let Some(scope_evidence) = scope else {
        return base;
    };
    let m = &space.metrics;
    Function {
        scope_evidence,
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
    let compat::Parsed { ast, erased, .. } = compat::parse(&hint.file, code, lang).ok()?;
    if ast.as_tree_sitter().root_node().has_error() {
        return None;
    }
    let nodes = classify(&ast, erased);
    let raw = ast
        .metrics(MetricsOptions::default().with_only(&[Metric::Cognitive]))
        .ok()?;
    for (space, &node) in function_spaces(&raw).into_iter().zip(&nodes.functions) {
        if node.start_position() != start || !same_range(space, node) {
            continue;
        }
        let mut f = function(space, node, code, &nodes, None);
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
        let scope = function_scope(n, code, nodes);
        let mut f = function(space, n, code, nodes, Some(scope));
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
}

pub(crate) fn scan(source: &Source, code: &str) -> Result<ScannedFile, String> {
    let name = source.path;
    let lang = language(Path::new(name)).ok_or("Unsupported extension")?;
    let compat::Parsed {
        ast,
        labels: syntax_adaptations,
        erased,
    } = compat::parse(name, code, lang)?;
    let mut file = FileReport {
        path: name.to_string(),
        language: lang.name().into(),
        engine: ENGINE,
        grammar_version: lang.grammar_version(),
        syntax_adaptations,
        lines: code.lines().count(),
        imports: BTreeSet::new(),
        exports: erased.exports,
        cohesion: vec![],
        todo_comments: 0,
        functions: vec![],
        estimates: vec![],
        bca: None,
        objective_estimates: vec![],
    };
    syntax::inspect(ast.as_tree_sitter().root_node(), code, &mut file, &erased)?;
    let raw = ast
        .metrics(MetricsOptions::default())
        .map_err(|e| e.to_string())?;
    let mut nodes = classify(&ast, erased);
    flatten(&raw, &mut nodes, code, &mut file.functions, &file.language)?;
    if nodes.functions.len() != file.functions.len() {
        return Err("Missing engine metrics for recognized functions".into());
    }
    let ambiguous_owners = AmbiguousOwners::collect(&mut nodes, code);
    for (function, &node) in file.functions.iter_mut().zip(&nodes.functions) {
        function.ambiguous_owner = function.lexical_scope().is_some_and(|scope| {
            (1..=scope.len()).any(|end| ambiguous_owners.contains(&scope[..end]))
        });
        function.ambiguous_owner |= nodes.properties.has_duplicate_owner(node);
    }
    file.bca = Some(raw);
    let hints = hints::collect(&file, code, &nodes, source.policy);
    Ok(ScannedFile { file, hints })
}

#[cfg(test)]
mod tests {
    fn array_targets(source: &str) -> Vec<Option<&str>> {
        let parsed = super::compat::parse("a.js", source, super::LANG::Javascript).unwrap();
        let mut nodes = super::classify(&parsed.ast, parsed.erased);
        let owner = nodes.owner_nodes[0];
        let value = owner.child_by_field_name("value");
        let mut targets = Vec::new();
        for function in nodes.functions {
            let target = super::bindings::target_for_function(
                &mut nodes.properties,
                owner,
                value,
                function,
                source,
            );
            targets.push(match target {
                Some(node) => source.get(node.byte_range()),
                None => None,
            });
        }
        targets
    }

    #[test]
    fn array_bindings_count_holes_and_unwrap_defaults() {
        assert_eq!(
            array_targets(
                "const [, a, /* gap */ , b = 0] = [()=>0, ()=>1, , /* value */ ()=>3, ()=>4];"
            ),
            [None, Some("a"), Some("b"), None]
        );
    }

    #[test]
    fn nested_arrays_resolve_each_slot_in_its_own_pattern() {
        assert_eq!(
            array_targets(
                "const [[a], [b, c], [d, e]] = [[()=>1, ()=>2], [()=>3], [()=>4, ()=>5]];"
            ),
            [Some("a"), None, Some("b"), Some("d"), Some("e")]
        );
    }

    #[test]
    fn array_bindings_keep_the_pattern_from_rest_or_spread_onward() {
        assert_eq!(
            array_targets("const [a, , ...tail] = [()=>0, ()=>1, ()=>2, ()=>3];"),
            [
                Some("a"),
                None,
                Some("[a, , ...tail]"),
                Some("[a, , ...tail]")
            ]
        );
        assert_eq!(
            array_targets("const [a, b, c] = [()=>0, ...[()=>1], ()=>2];"),
            [Some("a"), Some("[a, b, c]"), Some("[a, b, c]")]
        );
    }

    #[test]
    fn duplicate_pattern_keys_leave_other_methods_bound() {
        let source = r#"const { run: first, ["run"]: second, keep: local, ...rest } = {
            run() {}, keep() {}, missing() {}
        };"#;
        let before = crate::measure_source("a.js", source).unwrap().functions;
        let after = crate::measure_source("a.js", &source.replace("first", "renamed"))
            .unwrap()
            .functions;
        assert_eq!(before.len(), 3);
        assert_ne!(before[0].scope_evidence, after[0].scope_evidence);
        assert_eq!(before[1].scope_evidence, after[1].scope_evidence);
        assert_ne!(before[2].scope_evidence, after[2].scope_evidence);
    }

    #[test]
    fn duplicate_property_only_marks_functions_under_the_same_path() {
        let source = "const data = {
                left: {key: {nested: {run() {}}}, key: 0},
                right: {key: {nested: {run() {}}}}
            };";
        let report =
            crate::measure_source("owners.js", &source.replace("key", &"k".repeat(1024))).unwrap();
        assert_eq!(report.functions.len(), 2);
        assert!(report.functions[0].ambiguous_owner);
        assert!(!report.functions[1].ambiguous_owner);
    }

    #[test]
    fn duplicate_properties_do_not_depend_on_the_object_parent() {
        for template in [
            "module.exports = OBJECT;",
            "export default defineConfig(OBJECT);",
            "function make() { return OBJECT; }",
            "const items = [OBJECT];",
        ] {
            let source = template.replace(
                "OBJECT",
                "{ slot: { run() {} }, slot: { run() {} }, other: { keep() {} }, other, safe() {} }",
            );
            let report = crate::measure_source("a.js", &source).unwrap();
            let mut members = Vec::new();
            for function in &report.functions {
                if function.name != "make" {
                    members.push((function.name.as_str(), function.ambiguous_owner));
                }
            }
            assert_eq!(
                members,
                [
                    ("run", true),
                    ("run", true),
                    ("keep", true),
                    ("safe", false)
                ],
                "{source}"
            );
        }
    }

    #[test]
    fn shorthand_and_methods_can_shadow_a_property() {
        for sibling in [r"sl\u006ft", "slot() {}", "get slot() {}", "set slot(v) {}"] {
            let source = format!("const api = {{ ['slot']: {{ run() {{}} }}, {sibling} }};");
            let report = crate::measure_source("a.ts", &source).unwrap();
            assert_eq!(report.functions[0].name, "run");
            for function in report.functions {
                assert!(function.ambiguous_owner, "{sibling}");
            }
        }
    }

    #[test]
    fn only_colon_syntax_sets_the_prototype() {
        let source = r#"const api = {
            "__pr\u006fto__": { inherited() {} },
            ['__proto__']: { own() {} },
            __proto__() { function inner() {} }
        };"#;
        let report = crate::measure_source("a.js", source).unwrap();
        assert_eq!(report.functions.len(), 4);
        assert!(!report.functions[0].ambiguous_owner);
        for function in &report.functions[1..] {
            assert!(function.ambiguous_owner);
        }
    }
}
