use serde::{Deserialize, Serialize};

use super::{NamedSite, logos::PropertyFile};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Implementation {
    Logos(Box<PropertyFile>),
    Objc(Box<Classes>),
    Go(Box<Methods>),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Classes {
    pub parents: Vec<(Box<str>, Box<str>)>,
    pub implemented: Vec<Box<str>>,
    pub adopters: Vec<(Box<str>, Box<str>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MethodContract {
    pub name: Box<str>,
    pub private_methods: Vec<Box<str>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Methods {
    pub package: Box<str>,
    pub contracts: Vec<MethodContract>,
    pub receivers: Vec<(Box<str>, Box<str>)>,
    pub assertions: Vec<(NamedSite, Box<str>)>,
    pub uncertain: bool,
}
