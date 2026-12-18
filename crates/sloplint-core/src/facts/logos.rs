use serde::{Deserialize, Serialize};

use super::NamedSite;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyFile {
    pub package: Box<str>,
    pub contracts: Vec<Contract>,
    pub claims: Vec<Claim>,
    pub accessors: Vec<Accessor>,
    pub aliases: Vec<(Box<str>, Box<str>)>,
    pub parents: Vec<(Box<str>, Box<str>)>,
    pub embedded: Vec<Box<str>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contract {
    pub name: Box<str>,
    pub requirements: Vec<Requirement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Requirement {
    pub name: Box<str>,
    pub ty: Box<str>,
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    pub owner: Box<str>,
    pub interfaces: Vec<NamedSite>,
    pub fields: Vec<(Box<str>, Box<str>)>,
    pub generic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Access {
    Read,
    Write,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Accessor {
    pub owner: Box<str>,
    pub name: Box<str>,
    pub ty: Box<str>,
    pub access: Access,
}
