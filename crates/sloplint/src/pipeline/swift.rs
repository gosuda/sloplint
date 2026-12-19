//! Resolves Swift protocols to their lexical scope within a package and
//! Swift re-export candidates via a closed, literal SwiftPM manifest that
//! is tokenized, not evaluated; candidates the manifest does not prove are
//! dropped.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::iter::Peekable;
use std::vec::IntoIter;

use super::{Analyzed, Lang, Links, Pipeline};
use crate::fileio::read_capped_string;

pub(super) fn resolve_protocols(files: &mut [Analyzed]) {
    let mut protocols = HashSet::new();
    let mut pending = Vec::new();
    for file in files {
        let world = &mut file.output.world;
        if world.lang != Lang::Swift || !file.output.parsed {
            continue;
        }
        let package = world.package.as_str();
        for site in &world.abstractions {
            if site.name.contains('.') {
                protocols.insert((package, site.name.as_ref()));
            }
        }
        if !file.output.swift_scopes.is_empty() {
            pending.push((package, &mut world.impls, &file.output.swift_scopes));
        }
    }
    if protocols.is_empty() {
        return;
    }
    for (package, sites, scopes) in pending {
        for (index, owner) in scopes {
            if let Some(site) = sites.get_mut(*index)
                && let Some(name) = scoped_name(&protocols, package, owner, &site.name)
            {
                site.name = name;
            }
        }
    }
}

fn scoped_name(
    protocols: &HashSet<(&str, &str)>,
    package: &str,
    owner: &str,
    name: &str,
) -> Option<Box<str>> {
    let mut path = String::with_capacity(owner.len() + name.len() + 1);
    path.push_str(owner);
    while !path.is_empty() {
        let prefix = path.len();
        path.push('.');
        path.push_str(name);
        if protocols.contains(&(package, path.as_str())) {
            return Some(path.into_boxed_str());
        }
        path.truncate(path[..prefix].rfind('.').unwrap_or(0));
    }
    None
}

const MANIFEST: &str = "Package.swift";

pub(super) fn resolve_exports(pipe: &Pipeline<'_>, files: &mut [Analyzed]) {
    if !files
        .iter()
        .any(|file| file.output.world.lang == Lang::Swift && file.output.world.barrel.is_some())
    {
        return;
    }
    let graph = Graph::load(pipe, files);
    for file in files.iter_mut() {
        let facts = &mut file.output.world;
        if facts.lang != Lang::Swift {
            continue;
        }
        let Some(exports) = &mut facts.barrel else {
            continue;
        };
        for candidates in exports {
            match graph.resolve(&file.rel, &candidates[..]) {
                Some(source) => *candidates = vec![source],
                None => candidates.clear(),
            }
        }
    }
}

struct Target {
    name: String,
    dependencies: Vec<usize>,
    source: String,
}

#[derive(Default)]
struct Graph {
    packages: Vec<Vec<Target>>,
    /// The `(package, target)` listing each source. A source has one owner:
    /// target paths stay inside their package, and a package listing a source
    /// inside a nested package is rejected.
    owners: HashMap<String, (usize, usize)>,
}

impl Graph {
    fn load(pipe: &Pipeline<'_>, files: &[Analyzed]) -> Self {
        let sources: HashSet<&str> = files
            .iter()
            .filter(|file| file.output.world.lang == Lang::Swift)
            .map(|file| file.rel.as_str())
            .collect();
        let roots: HashSet<&str> = sources
            .iter()
            .filter_map(|&rel| manifest_dir(rel))
            .collect();
        let mut graph = Self::default();
        for &dir in &roots {
            let Some(targets) = package(pipe, dir, &sources, &roots) else {
                continue;
            };
            let index = graph.packages.len();
            for (slot, target) in targets.iter().enumerate() {
                graph.owners.insert(target.source.clone(), (index, slot));
            }
            graph.packages.push(targets);
        }
        graph
    }

    /// The source of the direct dependency that the single candidate names,
    /// in the target owning `head`.
    fn resolve(&self, head: &str, candidates: &[String]) -> Option<String> {
        let [module] = candidates else {
            return None;
        };
        let &(package, target) = self.owners.get(head)?;
        let targets = &self.packages[package];
        let dependency = targets[target]
            .dependencies
            .iter()
            .copied()
            .find(|&index| targets[index].name == *module)?;
        Some(targets[dependency].source.clone())
    }
}

fn manifest_dir(rel: &str) -> Option<&str> {
    let dir = rel.strip_suffix(MANIFEST)?;
    if dir.is_empty() {
        return Some(dir);
    }
    dir.strip_suffix('/')
}

/// The targets of the package rooted at `dir`, when SwiftPM selects its
/// `Package.swift`, every target owns one analyzed source outside nested
/// packages, and the dependency edges name existing targets without a cycle.
fn package(
    pipe: &Pipeline<'_>,
    dir: &str,
    sources: &HashSet<&str>,
    roots: &HashSet<&str>,
) -> Option<Vec<Target>> {
    let base = pipe.root.join(dir);
    for entry in fs::read_dir(&base).ok()? {
        if entry
            .ok()?
            .file_name()
            .as_encoded_bytes()
            .starts_with(b"Package@swift")
        {
            return None;
        }
    }
    let text = read_capped_string(
        &base.join(MANIFEST),
        pipe.config.project.max_file_bytes,
        Links::NoFollow,
    )
    .ok()?;
    let declared = manifest(&text)?;
    let mut names = HashMap::new();
    for (index, target) in declared.iter().enumerate() {
        if names.insert(target.name, index).is_some() {
            return None;
        }
    }
    let mut owned = HashSet::new();
    let mut targets = Vec::with_capacity(declared.len());
    for target in declared {
        let source = if dir.is_empty() {
            format!("{}/{}", target.path, target.source)
        } else {
            format!("{dir}/{}/{}", target.path, target.source)
        };
        let rel = sources.get(source.as_str()).copied()?;
        if nested(roots, dir, rel) || !owned.insert(rel) {
            return None;
        }
        targets.push(Target {
            name: target.name.to_owned(),
            dependencies: target
                .dependencies
                .iter()
                .map(|name| names.get(name).copied())
                .collect::<Option<_>>()?,
            source,
        });
    }
    acyclic(&targets).then_some(targets)
}

/// Whether `source` lies inside the directory of a package nested in `dir`.
fn nested(roots: &HashSet<&str>, dir: &str, source: &str) -> bool {
    let mut path = source;
    while let Some((parent, _)) = path.rsplit_once('/') {
        if parent.len() <= dir.len() {
            return false;
        }
        if roots.contains(parent) {
            return true;
        }
        path = parent;
    }
    false
}

fn acyclic(targets: &[Target]) -> bool {
    let mut waiting: Vec<usize> = targets
        .iter()
        .map(|target| target.dependencies.len())
        .collect();
    let mut dependents = vec![Vec::new(); targets.len()];
    for (index, target) in targets.iter().enumerate() {
        for &dependency in &target.dependencies {
            dependents[dependency].push(index);
        }
    }
    let mut ready: Vec<usize> = (0..targets.len())
        .filter(|&index| waiting[index] == 0)
        .collect();
    let mut built = 0;
    while let Some(index) = ready.pop() {
        built += 1;
        for &dependent in &dependents[index] {
            waiting[dependent] -= 1;
            if waiting[dependent] == 0 {
                ready.push(dependent);
            }
        }
    }
    built == targets.len()
}

struct Declared<'s> {
    name: &'s str,
    dependencies: Vec<&'s str>,
    path: &'s str,
    source: &'s str,
}

/// The whole manifest must be exactly
/// `import PackageDescription` and `let package = Package(name:targets:)`
/// under a 6.x tools version, where each target is
/// `.target(name:dependencies:path:sources:)` with literal arguments, a single
/// `.swift` file in `sources`, and only `.target(name:)` dependencies.
fn manifest(text: &str) -> Option<Vec<Declared<'_>>> {
    let mut parser = Parser {
        tokens: tokens(tools_body(text)?)?.into_iter().peekable(),
    };
    for word in ["import", "PackageDescription", "let", "package"] {
        parser.word(word)?;
    }
    parser.mark(b'=')?;
    parser.word("Package")?;
    parser.mark(b'(')?;
    parser.label("name")?;
    parser.text()?;
    parser.mark(b',')?;
    parser.label("targets")?;
    let targets = parser.list(Parser::target)?;
    parser.mark(b')')?;
    parser.tokens.next().is_none().then_some(targets)
}

/// The text after a first nonblank line of `// swift-tools-version: 6.N[.M]`.
fn tools_body(text: &str) -> Option<&str> {
    let (line, body) = text
        .trim_start_matches([' ', '\t', '\r', '\n'])
        .split_once('\n')?;
    let version = line
        .strip_prefix("//")?
        .trim_start_matches([' ', '\t'])
        .strip_prefix("swift-tools-version:")?
        .trim_matches([' ', '\t', '\r'])
        .strip_prefix("6.")?;
    let number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let valid = match version.split_once('.') {
        Some((minor, patch)) => number(minor) && number(patch),
        None => number(version),
    };
    valid.then_some(body)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token<'s> {
    Word(&'s str),
    Text(&'s str),
    Mark(u8),
}

/// Identifiers, escape-free single-line strings, punctuation, and `//`
/// comments; any other byte rejects the manifest.
fn tokens(text: &str) -> Option<Vec<Token<'_>>> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let start = at;
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => at += 1,
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                at = text[at..].find('\n').map_or(bytes.len(), |end| at + end);
            }
            b'"' => {
                let end = at + 1 + text[at + 1..].find(['"', '\\', '\r', '\n'])?;
                if bytes[end] != b'"' {
                    return None;
                }
                tokens.push(Token::Text(&text[at + 1..end]));
                at = end + 1;
            }
            b'(' | b')' | b'[' | b']' | b',' | b':' | b'.' | b'=' => {
                tokens.push(Token::Mark(byte));
                at += 1;
            }
            b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                at += text[at..]
                    .find(|c: char| c != '_' && !c.is_ascii_alphanumeric())
                    .unwrap_or(bytes.len() - at);
                tokens.push(Token::Word(&text[start..at]));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct Parser<'s> {
    tokens: Peekable<IntoIter<Token<'s>>>,
}

impl<'s> Parser<'s> {
    fn expect(&mut self, token: Token<'_>) -> Option<()> {
        (self.tokens.next()? == token).then_some(())
    }

    fn mark(&mut self, mark: u8) -> Option<()> {
        self.expect(Token::Mark(mark))
    }

    fn word(&mut self, word: &str) -> Option<()> {
        self.expect(Token::Word(word))
    }

    fn label(&mut self, label: &str) -> Option<()> {
        self.word(label)?;
        self.mark(b':')
    }

    fn text(&mut self) -> Option<&'s str> {
        match self.tokens.next()? {
            Token::Text(text) => Some(text),
            _ => None,
        }
    }

    /// `[item, ...]` with an optional trailing comma.
    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        self.mark(b'[')?;
        let mut items = Vec::new();
        while self.tokens.next_if_eq(&Token::Mark(b']')).is_none() {
            items.push(item(self)?);
            if self.tokens.next_if_eq(&Token::Mark(b',')).is_none() {
                self.mark(b']')?;
                break;
            }
        }
        Some(items)
    }

    fn target(&mut self) -> Option<Declared<'s>> {
        self.mark(b'.')?;
        self.word("target")?;
        self.mark(b'(')?;
        self.label("name")?;
        let name = self.text().filter(|name| identifier(name))?;
        self.mark(b',')?;
        let mut dependencies = Vec::new();
        if self
            .tokens
            .next_if_eq(&Token::Word("dependencies"))
            .is_some()
        {
            self.mark(b':')?;
            dependencies = self.list(Self::dependency)?;
            self.mark(b',')?;
        }
        self.label("path")?;
        let path = self.text().filter(|path| path.split('/').all(component))?;
        self.mark(b',')?;
        self.label("sources")?;
        let &[source] = self.list(Self::text)?.as_slice() else {
            return None;
        };
        self.mark(b')')?;
        let file = !source.contains('/')
            && source
                .strip_suffix(".swift")
                .is_some_and(|stem| !stem.is_empty());
        file.then_some(Declared {
            name,
            dependencies,
            path,
            source,
        })
    }

    fn dependency(&mut self) -> Option<&'s str> {
        self.mark(b'.')?;
        self.word("target")?;
        self.mark(b'(')?;
        self.label("name")?;
        let name = self.text()?;
        self.mark(b')')?;
        Some(name)
    }
}

/// An unescaped ASCII Swift identifier, so the SwiftPM module name equals the
/// target name.
fn identifier(name: &str) -> bool {
    name.bytes()
        .next()
        .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
        && name
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
}

fn component(part: &str) -> bool {
    !matches!(part, "" | "." | "..")
}
