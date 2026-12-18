use std::collections::{HashMap, HashSet};

use crate::config::Strictness;
use crate::facts::{TypeModule, TypeSource};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, Preset, RuleInfo, WorldFile, WorldRule};
use crate::rules::{EmptyOptions, parse_options};

mod kotlin;
mod objc;
mod quint;
mod rust;
mod scala;

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/barrel-file",
    family: Family::Slop,
    summary: "barrel files re-exporting from other barrel files",
    why: "Chained re-exports add hops between a name and its definition.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Off,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::World(build),
};

fn preset(strictness: Strictness) -> Preset {
    let level = match strictness {
        Strictness::Minimal | Strictness::Basic => Level::Off,
        Strictness::Standard | Strictness::Strict => Level::At(Severity::Minor),
    };
    Preset {
        level,
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table) -> Result<Box<dyn WorldRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(BarrelFile))
}

struct BarrelFile;

impl WorldRule for BarrelFile {
    fn check(&self, files: &[WorldFile<'_>], out: &mut Vec<Finding>) {
        let has_paths = files
            .iter()
            .any(|file| file.facts.lang != Lang::Rust && file.facts.barrel.is_some());
        let has_aliases = files.iter().any(|file| {
            file.facts
                .type_module
                .as_ref()
                .is_some_and(|module| !module.sources.is_empty())
        });
        if !has_paths && !has_aliases {
            return;
        }
        let paths = has_paths.then(|| PathIndex::new(files));
        let declarations = has_aliases.then(|| declared_chains(files));
        for file in files.iter().filter(|file| eligible(file)) {
            let message = match &file.facts.barrel {
                Some(targets) if file.facts.lang != Lang::Rust => {
                    paths.as_ref().and_then(|index| index.chain(file, targets))
                }
                _ => declarations
                    .as_ref()
                    .and_then(|chains| chains.get(file.path))
                    .map(|target| format!("barrel file re-exports from another barrel `{target}`")),
            };
            let Some(message) = message else {
                continue;
            };
            out.push(Finding::at_file(
                file.path,
                INFO.id,
                Severity::Minor,
                message,
                "import from the defining module directly and delete the pass-through re-exports"
                    .to_string(),
            ));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathRole {
    Excluded,
    Local,
    Barrel,
}

struct PathIndex<'a> {
    files: HashMap<&'a str, PathRole>,
    umbrellas: HashSet<&'a str>,
}

impl<'a> PathIndex<'a> {
    fn new(files: &[WorldFile<'a>]) -> Self {
        let mut entries: HashMap<_, _> = files
            .iter()
            .map(|file| {
                let role = if eligible(file) {
                    PathRole::Local
                } else {
                    PathRole::Excluded
                };
                (file.path, role)
            })
            .collect();
        for file in files
            .iter()
            .filter(|file| eligible(file) && file.facts.lang != Lang::ObjC)
        {
            let Some(exports) = &file.facts.barrel else {
                continue;
            };
            let live = exports.iter().any(|paths| {
                !paths.is_empty()
                    && (!matches!(file.facts.lang, Lang::Dart | Lang::Swift)
                        || paths.iter().all(|path| {
                            path != file.path
                                && matches!(
                                    entries.get(path.as_str()),
                                    Some(PathRole::Local | PathRole::Barrel)
                                )
                        }))
            });
            if live {
                entries.insert(file.path, PathRole::Barrel);
            }
        }
        Self {
            files: entries,
            umbrellas: objc::umbrellas(files),
        }
    }

    fn chain(&self, file: &WorldFile<'_>, exports: &[Vec<String>]) -> Option<String> {
        if file.facts.lang == Lang::ObjC && !self.umbrellas.contains(file.path) {
            return None;
        }
        exports.iter().find_map(|paths| {
            let target = if file.facts.lang == Lang::Dart {
                let first = paths.first()?;
                if !paths.iter().all(|path| {
                    path != file.path && self.files.get(path.as_str()) == Some(&PathRole::Barrel)
                }) {
                    return None;
                }
                if paths.iter().any(|path| path != first) {
                    return Some(
                        "every branch of a conditional export re-exports from another barrel"
                            .to_owned(),
                    );
                }
                first
            } else if file.facts.lang == Lang::ObjC {
                paths
                    .iter()
                    .find(|path| self.umbrellas.contains(path.as_str()))?
            } else {
                let (path, role) = paths
                    .iter()
                    .find_map(|path| self.files.get_key_value(path.as_str()))?;
                if *role != PathRole::Barrel {
                    return None;
                }
                *path
            };
            Some(format!(
                "barrel file re-exports from another barrel `{target}`"
            ))
        })
    }
}

type Symbol<'a> = (&'a str, &'a str);
type Declaration<'a> = (Lang, &'a str, Option<Symbol<'a>>);
type Declarations<'a> = HashMap<Declaration<'a>, Option<TypeSite<'a>>>;
struct Packages<'a> {
    directories: HashMap<(Lang, &'a str), Option<&'a str>>,
    mounts: rust::Mounts<'a>,
    scala: scala::Targets<'a>,
}

impl<'a> Packages<'a> {
    fn new(files: &[WorldFile<'a>]) -> Self {
        Self {
            directories: HashMap::new(),
            mounts: rust::Mounts::from_files(files),
            scala: scala::targets(files),
        }
    }
}

#[derive(Clone, Copy)]
struct TypeSite<'a> {
    path: &'a str,
    module: &'a TypeModule,
    sources: &'a [TypeSource],
    symbol: Option<Symbol<'a>>,
}

impl<'a> TypeSite<'a> {
    fn targets(
        self,
        (lang, scope, _): Declaration<'a>,
        index: &Declarations<'a>,
        packages: &Packages<'a>,
    ) -> impl Iterator<Item = (Declaration<'a>, TypeSite<'a>)> {
        self.sources.iter().filter_map(move |source| {
            let (target, package) = match source {
                TypeSource::SamePackage => (scope, Some(self.module.package.as_ref())),
                TypeSource::Package(package) => (package.as_ref(), None),
                TypeSource::Unnamed(_)
                | TypeSource::RustModule { .. }
                | TypeSource::KotlinNested { .. } => return None,
                TypeSource::RustSibling(name) => (packages.mounts.sibling(self.path, name)?, None),
                TypeSource::ScalaRelative(path) => {
                    (*packages.scala.get(&(self.path, path.as_ref()))?, None)
                }
                TypeSource::ScalaNamespace(_) | TypeSource::ScalaScopes(_) => return None,
                TypeSource::Imported { unnamed, package } => {
                    (self.imported(lang, *unnamed, package, packages)?, None)
                }
            };
            let key = (lang, target, self.symbol);
            let site = (*index.get(&key)?)?;
            package
                .is_none_or(|p| p == &*site.module.package)
                .then_some((key, site))
        })
    }

    fn imported(
        self,
        lang: Lang,
        unnamed: usize,
        package: &str,
        packages: &Packages<'a>,
    ) -> Option<&'a str> {
        let TypeSource::Unnamed(directories) = self.module.sources.get(unnamed)? else {
            return None;
        };
        let mut selected = None;
        for directory in directories.iter() {
            let directory: &'a str = directory;
            let declared = (*packages.directories.get(&(lang, directory))?)?;
            if declared == package && selected.replace(directory).is_some() {
                return None;
            }
        }
        selected
    }
}

fn eligible(file: &WorldFile<'_>) -> bool {
    file.parsed && INFO.roles.shift(file.facts.role) != Shift::Off
}

fn declared_chains<'a>(files: &[WorldFile<'a>]) -> HashMap<&'a str, &'a str> {
    let mut index = Declarations::new();
    let mut forwarders = Vec::new();
    let mut packages = Packages::new(files);
    let mut classifiers = kotlin::Classifiers::default();
    for file in files.iter().filter(|file| eligible(file)) {
        let Some(module) = &file.facts.type_module else {
            continue;
        };
        let lang = file.facts.lang;
        if lang == Lang::Kotlin {
            classifiers.register(file.path, module);
        }
        let scope = match lang {
            Lang::Go | Lang::Logos => {
                let directory = file.path.rsplit_once('/').map_or("", |(dir, _)| dir);
                let declared = packages
                    .directories
                    .entry((lang, directory))
                    .or_insert(Some(&*module.package));
                if *declared != Some(&*module.package) {
                    *declared = None;
                }
                directory
            }
            _ => module.package.as_ref(),
        };
        let mut insert =
            |name: Option<&'a str>, sources: &'a [TypeSource], symbol: Option<&'a str>| {
                let name = name.map(|n| quint::symbol(lang, n));
                let symbol = symbol.map(|n| quint::symbol(lang, n));
                let key = (lang, scope, name);
                let site = TypeSite {
                    path: file.path,
                    module,
                    sources,
                    symbol,
                };
                index
                    .entry(key)
                    .and_modify(|site| *site = None)
                    .or_insert(Some(site));
                if !sources.is_empty() {
                    forwarders.push(key);
                }
            };
        if lang == Lang::Cpp {
            insert(None, &module.sources, None);
            continue;
        }
        for declaration in &module.declarations {
            let name = Some(declaration.name.as_ref());
            match &declaration.target {
                Some(target) => {
                    if let Some(source) = module.sources.get(target.source) {
                        insert(name, std::slice::from_ref(source), Some(&target.name));
                    }
                }
                None => insert(name, &[], None),
            }
        }
    }
    classifiers.resolve(&mut index, &forwarders);
    quint::expand(&mut index, &mut forwarders);
    retain_resolved(&mut index, &packages, &forwarders);
    let mut chains = HashMap::new();
    for key in forwarders {
        let Some(&Some(site)) = index.get(&key) else {
            continue;
        };
        if let Some((_, next)) = site
            .targets(key, &index, &packages)
            .find(|(_, next)| !next.sources.is_empty() && next.path != site.path)
        {
            chains.entry(site.path).or_insert(next.path);
        }
    }
    chains
}

fn retain_resolved<'a>(
    index: &mut Declarations<'a>,
    packages: &Packages<'a>,
    forwarders: &[Declaration<'a>],
) {
    let mut dependents = HashMap::<_, Vec<_>>::new();
    let mut pending = HashMap::new();
    let mut ready = Vec::new();
    for &key in forwarders {
        let Some(site) = index[&key] else {
            continue;
        };
        let mut count = 0usize;
        for (target, next) in site.targets(key, index, packages) {
            if !next.sources.is_empty() {
                dependents.entry(target).or_default().push(key);
                count += 1;
            }
        }
        if count == 0 {
            ready.push(key);
        } else {
            pending.insert(key, count);
        }
    }
    while let Some(key) = ready.pop() {
        if let Some(site) = index[&key]
            && !site
                .targets(key, index, packages)
                .any(|(_, next)| next.path != site.path)
        {
            index.insert(key, None);
        }
        let Some(waiting) = dependents.remove(&key) else {
            continue;
        };
        for dependent in waiting {
            if let Some(count) = pending.get_mut(&dependent) {
                *count -= 1;
                if *count == 0 {
                    ready.push(dependent);
                }
            }
        }
    }
    for (key, count) in pending {
        if count > 0 {
            index.insert(key, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{NamedSite, TypeDeclaration, TypeTarget, WorldFacts};
    use crate::lang::Lang;

    fn facts(barrel: Option<Vec<Vec<String>>>) -> WorldFacts {
        WorldFacts {
            lang: Lang::TypeScript,
            role: crate::role::CodeRole::Library,
            regions: Vec::new(),
            package: String::new(),
            package_from_manifest: false,
            has_inline_tests: false,
            public_functions: 0,
            definitions: Vec::new(),
            abstractions: Vec::new(),
            impls: Vec::new(),
            type_module: None,
            barrel,
            imports: Vec::new(),
            reexports: Vec::new(),
        }
    }

    fn go_facts(
        package: &str,
        sources: Vec<TypeSource>,
        declarations: &[(&str, Option<(usize, &str)>)],
    ) -> WorldFacts {
        let mut world = facts(None);
        world.lang = Lang::Go;
        world.type_module = Some(TypeModule {
            package: package.into(),
            declarations: declarations
                .iter()
                .map(|&(name, target)| TypeDeclaration {
                    name: name.into(),
                    target: target.map(|(source, name)| TypeTarget {
                        source,
                        name: name.into(),
                    }),
                })
                .collect(),
            sources,
        });
        world
    }

    fn objc_facts(imports: &[&str], definitions: &[&str]) -> WorldFacts {
        let mut world = facts((!imports.is_empty()).then(|| {
            imports
                .iter()
                .map(|path| vec![(*path).to_owned()])
                .collect()
        }));
        world.lang = Lang::ObjC;
        world.definitions = definitions
            .iter()
            .map(|name| NamedSite {
                name: (*name).into(),
                line: 1,
                column: 1,
            })
            .collect();
        world
    }

    fn reported(files: &[WorldFile<'_>]) -> Vec<String> {
        let mut out = Vec::new();
        BarrelFile.check(files, &mut out);
        out.iter().map(|finding| finding.path.to_string()).collect()
    }

    #[test]
    fn unnamed_imports_resolve_only_when_every_directory_declares_one_package() {
        let relay = go_facts(
            "relay",
            vec![
                TypeSource::Unnamed(Box::from(["alpha".into(), "gamma".into()])),
                TypeSource::Imported {
                    unnamed: 0,
                    package: "beta".into(),
                },
            ],
            &[("Product", Some((1, "Item")))],
        );
        let forward = go_facts(
            "beta",
            vec![TypeSource::SamePackage],
            &[("Item", Some((0, "Record")))],
        );
        let data = go_facts("beta", Vec::new(), &[("Record", None)]);
        let other = go_facts("gamma", Vec::new(), &[("Other", None)]);
        let mut files = vec![
            WorldFile {
                parsed: true,
                path: "relay/relay.go",
                facts: &relay,
            },
            WorldFile {
                parsed: true,
                path: "alpha/forward.go",
                facts: &forward,
            },
            WorldFile {
                parsed: true,
                path: "alpha/data.go",
                facts: &data,
            },
            WorldFile {
                parsed: true,
                path: "gamma/other.go",
                facts: &other,
            },
        ];
        assert_eq!(reported(&files), ["relay/relay.go"]);
        files.pop();
        assert!(
            reported(&files).is_empty(),
            "an unscanned directory could also declare package beta"
        );
    }

    #[test]
    fn findings_follow_file_order_and_name_the_first_barrel_target() {
        let rule = BarrelFile;
        let zed = facts(Some(vec![vec![
            "missing.ts".to_string(),
            "b.ts".to_string(),
        ]]));
        let ay = facts(Some(vec![
            vec!["leaf.ts".to_string()],
            vec!["b.ts".to_string()],
        ]));
        let bee = facts(Some(vec![vec!["leaf.ts".to_string()]]));
        let leaf = facts(None);
        let files = [
            WorldFile {
                parsed: true,
                path: "z.ts",
                facts: &zed,
            },
            WorldFile {
                parsed: true,
                path: "a.ts",
                facts: &ay,
            },
            WorldFile {
                parsed: true,
                path: "b.ts",
                facts: &bee,
            },
            WorldFile {
                parsed: true,
                path: "leaf.ts",
                facts: &leaf,
            },
        ];
        let mut out = Vec::new();
        rule.check(&files, &mut out);
        let order: Vec<String> = out.iter().map(|finding| finding.path.to_string()).collect();
        assert_eq!(order, ["z.ts".to_string(), "a.ts".to_string()]);
        assert!(
            out[0].message.contains("`b.ts`"),
            "z.ts must name its barrel target: {}",
            out[0].message
        );
        assert!(
            out[1].message.contains("`b.ts`"),
            "a.ts must name its barrel target: {}",
            out[1].message
        );
    }

    #[test]
    fn no_barrel_file_reports_nothing() {
        let rule = BarrelFile;
        let plain = facts(None);
        let files = [WorldFile {
            parsed: true,
            path: "a.ts",
            facts: &plain,
        }];
        let mut out = Vec::new();
        rule.check(&files, &mut out);
        assert!(
            out.is_empty(),
            "a tree without barrels must report nothing: {out:?}"
        );
    }

    #[test]
    fn package_only_barrel_target_stays_silent() {
        let rule = BarrelFile;
        let top = facts(Some(vec![vec!["b.ts".to_string()]]));
        let package_only = facts(Some(vec![Vec::new()]));
        let files = [
            WorldFile {
                parsed: true,
                path: "a.ts",
                facts: &top,
            },
            WorldFile {
                parsed: true,
                path: "b.ts",
                facts: &package_only,
            },
        ];
        let mut out = Vec::new();
        rule.check(&files, &mut out);
        assert!(
            out.is_empty(),
            "a barrel that only re-exports a package specifier hides no local module: {out:?}"
        );
    }

    #[test]
    fn objc_umbrella_is_a_barrel_only_when_every_quoted_import_reaches_objc_definitions() {
        let kit = objc_facts(&["Public/Core.h"], &[]);
        let core = objc_facts(&["Public/Engine.h", "Public/Session.h"], &[]);
        let engine = objc_facts(&[], &["Engine"]);
        let session = objc_facts(&[], &["Session"]);
        let mut c_session = objc_facts(&[], &["Session"]);
        c_session.lang = Lang::C;
        let forward_only = objc_facts(&[], &[]);
        let chain = |leaf: Option<&WorldFacts>| {
            let mut files = vec![
                WorldFile {
                    parsed: true,
                    path: "Kit.h",
                    facts: &kit,
                },
                WorldFile {
                    parsed: true,
                    path: "Public/Core.h",
                    facts: &core,
                },
                WorldFile {
                    parsed: true,
                    path: "Public/Engine.h",
                    facts: &engine,
                },
            ];
            files.extend(leaf.map(|facts| WorldFile {
                parsed: true,
                path: "Public/Session.h",
                facts,
            }));
            reported(&files)
        };
        assert_eq!(
            chain(Some(&session)),
            ["Kit.h"],
            "every import of Public/Core.h defines an Objective-C type"
        );
        assert!(
            chain(Some(&c_session)).is_empty(),
            "a C header is no concrete Objective-C leaf"
        );
        assert!(
            chain(Some(&forward_only)).is_empty(),
            "an Objective-C header without definitions is no concrete leaf"
        );
        assert!(
            chain(None).is_empty(),
            "an import missing from the scan cannot prove Public/Core.h a barrel"
        );
    }

    #[test]
    fn objc_umbrellas_reach_definitions_transitively_and_never_through_a_cycle() {
        let top = objc_facts(&["Mid.h"], &[]);
        let mid = objc_facts(&["Inner.h"], &[]);
        let inner = objc_facts(&["Engine.h"], &[]);
        let engine = objc_facts(&[], &["Engine"]);
        let deep = [
            WorldFile {
                parsed: true,
                path: "Top.h",
                facts: &top,
            },
            WorldFile {
                parsed: true,
                path: "Mid.h",
                facts: &mid,
            },
            WorldFile {
                parsed: true,
                path: "Inner.h",
                facts: &inner,
            },
            WorldFile {
                parsed: true,
                path: "Engine.h",
                facts: &engine,
            },
        ];
        assert_eq!(
            reported(&deep),
            ["Top.h", "Mid.h"],
            "Inner.h forwards to a definition, so only its importers chain barrels"
        );
        let entry = objc_facts(&["First.h"], &[]);
        let first = objc_facts(&["Second.h"], &[]);
        let second = objc_facts(&["First.h"], &[]);
        let cycle = [
            WorldFile {
                parsed: true,
                path: "Top.h",
                facts: &entry,
            },
            WorldFile {
                parsed: true,
                path: "First.h",
                facts: &first,
            },
            WorldFile {
                parsed: true,
                path: "Second.h",
                facts: &second,
            },
        ];
        assert!(
            reported(&cycle).is_empty(),
            "umbrellas that only import each other reach no definition"
        );
    }
}
