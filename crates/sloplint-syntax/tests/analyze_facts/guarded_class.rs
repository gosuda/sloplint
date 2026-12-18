//! `guarded_class` (`#if`/`#else`-split class head with a shared body) must
//! feed the same facts a `class_specifier` does: the type name, its bases from
//! every preproc arm, member visibility through access markers, and the class
//! container for out-of-line definitions.

use sloplint_core::facts::Visibility;
use sloplint_core::lang::Lang;

use crate::support::run_clean;

const GUARDED: &str = "namespace QtWidgets {
#ifdef PYTHON_BINDINGS
class DOCKS_EXPORT DockWidget : public QWidget, public Core::View
#else
class DOCKS_EXPORT DockWidget : public QtWidgets::View<QWidget>, public Core::View
#endif
{
    Q_OBJECT
public:
    void method() {}
    void method2();
private:
    void helper() {}
};
}
void QtWidgets::DockWidget::method2() {}
";

const GUARDED_STRUCT: &str = "#ifdef WIDE
struct Pair : public Base
#else
struct Pair : public Other
#endif
{
    int member_fn() { return 0; }
};
";

#[test]
fn a_guarded_class_yields_its_name_bases_and_members() {
    let analysis = run_clean(Lang::Cpp, "views/dock.h", GUARDED);
    let facts = &analysis.facts;
    let types: Vec<&str> = facts.types.iter().map(|t| t.name).collect();
    assert!(
        types.contains(&"DockWidget"),
        "DockWidget is a type: {types:?}"
    );

    let impls: Vec<&str> = facts.impls.iter().map(|i| i.name).collect();
    for base in ["QWidget", "View"] {
        assert!(
            impls.contains(&base),
            "{base} is an impl of the guarded class: {impls:?}"
        );
    }

    let method = facts
        .functions
        .iter()
        .find(|f| f.name == "method")
        .expect("in-body method definition is a function fact");
    assert!(method.is_method, "DockWidget::method is a class method");
    assert_eq!(
        method.visibility,
        Visibility::Exported,
        "after public: the member is exported"
    );
    let helper = facts
        .functions
        .iter()
        .find(|f| f.name == "helper")
        .expect("in-body helper definition is a function fact");
    assert_eq!(
        helper.visibility,
        Visibility::Private,
        "after private: the member is private"
    );

    let outline = facts
        .functions
        .iter()
        .find(|f| f.name == "method2")
        .expect("out-of-line method definition is a function fact");
    assert!(
        outline.is_method,
        "DockWidget::method2 resolves its class scope"
    );
}

#[test]
fn a_guarded_struct_defaults_members_public() {
    let analysis = run_clean(Lang::Cpp, "pair.h", GUARDED_STRUCT);
    let facts = &analysis.facts;
    let types: Vec<&str> = facts.types.iter().map(|t| t.name).collect();
    assert!(types.contains(&"Pair"), "Pair is a type: {types:?}");
    let impls: Vec<&str> = facts.impls.iter().map(|i| i.name).collect();
    for base in ["Base", "Other"] {
        assert!(impls.contains(&base), "{base} is an impl: {impls:?}");
    }
    let member = facts
        .functions
        .iter()
        .find(|f| f.name == "member_fn")
        .expect("in-body struct member is a function fact");
    assert!(member.is_method);
    assert_eq!(
        member.visibility,
        Visibility::Exported,
        "struct members default public"
    );
}

const GUARDED_GENERIC_BASE: &str = "#ifdef WRAPPED
class Item : public Wrap<int>
#else
class Item : public Wrap
#endif
{
    void m() {}
};
";

#[test]
fn generic_and_plain_bases_of_one_name_both_survive() {
    let analysis = run_clean(Lang::Cpp, "item.h", GUARDED_GENERIC_BASE);
    let impls = &analysis.facts.impls;
    let wraps: Vec<_> = impls.iter().filter(|i| i.name == "Wrap").collect();
    assert!(
        wraps.iter().any(|i| i.is_generic),
        "Wrap<int> arm survives dedup: {impls:?}"
    );
    assert!(
        wraps.iter().any(|i| !i.is_generic),
        "concrete Wrap survives dedup next to Wrap<int>: {impls:?}"
    );
}

#[test]
fn guarded_constructors_and_destructors_keep_their_shared_bodies() {
    let source = "\
namespace widgets { struct Panel { Panel(bool, bool); ~Panel(); }; }
void start(bool, bool);
void stop();
#if defined(X)
inline widgets::Panel::Panel(bool on, bool debug)
#elif defined(Y)
widgets::Panel::Panel(bool on,bool debug)
#else
widgets::Panel::Panel(bool on, /*mode*/ bool debug)
#endif
{ start(on, debug); }
#ifndef X
widgets::Panel::~Panel() noexcept
#else
inline widgets::Panel::~Panel() noexcept
#endif
{ stop(); }
";
    let facts = run_clean(Lang::Cpp, "panel.cpp", source).facts;
    let [ctor, dtor] = facts.functions.as_slice() else {
        panic!("expected one fact per shared body: {:?}", facts.functions);
    };
    assert_eq!((ctor.name, ctor.pos.line, ctor.end_line), ("Panel", 5, 11));
    assert_eq!(
        (dtor.name, dtor.pos.line, dtor.end_line),
        ("~Panel", 13, 17)
    );
    assert!(ctor.is_method && dtor.is_method);
    assert!(ctor.return_type.is_none() && dtor.return_type.is_none());
    let params: Vec<_> = ctor.params.iter().map(|p| (p.name, p.ty)).collect();
    assert_eq!(params, [("on", Some("bool")), ("debug", Some("bool"))]);
    assert!(dtor.params.is_empty());
    let callees: Vec<_> = facts.calls.iter().map(|call| call.callee).collect();
    assert_eq!(callees, ["start", "stop"]);
    assert_eq!((ctor.sole_call, dtor.sole_call), (Some(0), Some(1)));
}

#[test]
fn guarded_special_members_require_compatible_arms() {
    let source = "\
struct W { W(bool, bool); W(int, bool); ~W(); };
struct Other { ~Other(); };
void start(bool, bool);
void stop();
#ifdef X
W::W(bool on, bool debug)
#elif defined(Y)
W::W(int on, bool debug)
#else
W::W(bool on, bool debug)
#endif
{ start(on, debug); }
#ifdef X
Other::~Other()
#else
W::~W()
#endif
{ stop(); }
";
    let facts = run_clean(Lang::Cpp, "members.cpp", source).facts;
    assert!(facts.functions.is_empty());
}

#[test]
fn a_guarded_constructor_cannot_share_a_signature_with_a_typed_function() {
    let class_first = "\
void start(bool, bool);
#ifdef X
struct W { W(bool, bool); };
#else
namespace W { void W(bool, bool); }
#endif
#ifdef X
W::W(bool on, bool debug)
#else
void W::W(bool on, bool debug)
#endif
{ start(on, debug); }
";
    let namespace_first = "\
void start(bool, bool);
#ifdef X
namespace W { void W(bool, bool); }
#else
struct W { W(bool, bool); };
#endif
#ifdef X
void W::W(bool on, bool debug)
#else
W::W(bool on, bool debug)
#endif
{ start(on, debug); }
";
    for source in [class_first, namespace_first] {
        let facts = run_clean(Lang::Cpp, "mixed.cpp", source).facts;
        assert!(facts.functions.is_empty(), "{source}");
    }
}
