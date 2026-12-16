use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeModule {
    pub package: Box<str>,
    pub declarations: Vec<TypeDeclaration>,
    pub sources: Vec<TypeSource>,
}

impl TypeModule {
    pub fn discard_forwards(&mut self) {
        if !self.sources.is_empty() {
            self.sources.clear();
            for declaration in &mut self.declarations {
                declaration.target = None;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeDeclaration {
    pub name: Box<str>,
    pub target: Option<TypeTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeTarget {
    pub source: usize,
    pub name: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeSource {
    SamePackage,
    Package(Box<str>),
    /// Directories imported without a name; never a target by itself.
    Unnamed(Box<[Box<str>]>),
    /// The directory in `sources[unnamed]` whose files all declare `package`.
    Imported {
        unnamed: usize,
        package: Box<str>,
    },
    RustModule {
        name: Box<str>,
        path: Box<str>,
        conventional: bool,
    },
    RustSibling(Box<str>),
    ScalaRelative(Box<str>),
    ScalaScopes(Box<[usize]>),
    ScalaNamespace(Box<str>),
    KotlinNested {
        owner: usize,
        name: Box<str>,
    },
}
