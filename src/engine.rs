mod compat;
use crate::{FileReport, Function, syntax};
use big_code_analysis::tree_sitter::Node;
use big_code_analysis::{Ast, FuncSpace, LANG, MetricsOptions, SpaceKind, get_from_ext};
use big_code_analysis_ast::{self as tags, Checker, Getter, Search};
use std::collections::{BTreeSet, HashSet, VecDeque};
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

#[derive(Default)]
pub(crate) struct Index<'a> {
    functions: VecDeque<Node<'a>>,
    pub boundaries: HashSet<usize>,
    pub calls: HashSet<usize>,
}

fn index<C: Checker + Getter>(ast: &Ast) -> Index<'_> {
    let mut nodes = Index::default();
    ast.root_node().act_on_node(&mut |node, ancestors| {
        if C::promotes_to_func_space_with_code(node, ast.source(), ancestors)
            && C::get_space_kind_with_code(node, ast.source(), ancestors) == SpaceKind::Function
        {
            nodes.functions.push_back(node.as_tree_sitter());
            nodes.boundaries.insert(node.id());
        }
        if C::is_call_with_code(node, ast.source(), ancestors) {
            nodes.calls.insert(node.id());
        }
    });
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

fn function(space: &FuncSpace, n: Node, code: &str) -> Function {
    let m = &space.metrics;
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
    Function {
        name: name.into(),
        line: space.start_line,
        end: space.end_line,
        cyclomatic: m.cyclomatic.cyclomatic() as usize,
        cyclomatic_modified: m.cyclomatic.cyclomatic_modified() as usize,
        cognitive: m.cognitive.cognitive() as usize,
        exits: m.nexits.nexits() as usize,
        parameters: m.nargs.own_args() as usize,
        maintainability: (!m.mi.is_empty())
            .then(|| m.mi.visual_studio())
            .filter(|v| v.is_finite()),
        halstead_volume: finite(m.halstead.volume()),
        halstead_effort: finite(m.halstead.effort()),
        halstead_difficulty: finite(m.halstead.difficulty()),
        ..Default::default()
    }
}

fn flatten(
    space: &FuncSpace,
    nodes: &mut Index,
    code: &str,
    out: &mut Vec<Function>,
    language: &str,
) -> Result<(), String> {
    if space.kind == SpaceKind::Function {
        let line = space.start_line;
        let n = nodes
            .functions
            .pop_front()
            .ok_or_else(|| format!("line {line}: missing function node"))?;
        let end = n.end_position();
        if n.start_position().row + 1 != line
            || end.row + usize::from(end.column > 0) != space.end_line
        {
            return Err(format!(
                "line {line}: engine and syntax tree disagree on function range"
            ));
        }
        let mut f = function(space, n, code);
        syntax::enrich(&mut f, n, code, nodes, language);
        out.push(f);
    }
    for child in &space.spaces {
        flatten(child, nodes, code, out, language)?;
    }
    Ok(())
}

pub fn scan(name: &str, code: &str) -> Result<FileReport, String> {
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
        cohesion: vec![],
        todo_comments: 0,
        functions: vec![],
        estimates: vec![],
        bca: None,
        objective_estimates: vec![],
    };
    syntax::inspect(ast.as_tree_sitter().root_node(), code, &mut file)?;
    let raw = ast
        .metrics(MetricsOptions::default())
        .map_err(|e| e.to_string())?;
    let mut nodes = classify(&ast);
    flatten(&raw, &mut nodes, code, &mut file.functions, &file.language)?;
    if !nodes.functions.is_empty() {
        return Err("Missing engine metrics for recognized functions".into());
    }
    file.bca = Some(raw);
    Ok(file)
}
