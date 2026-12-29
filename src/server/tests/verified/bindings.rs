pub(super) const BEFORE: &str =
    "fn f(){\nlet a=0;use_it(a);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";
pub(super) const AFTER: &str =
    "fn f(){\nlet b=0;use_it(b);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";

pub(super) fn with_missing_name(policy: &str, scope: &str) -> String {
    let both = policy.replace("Rename a to b", "Rename a to b and lost to found");
    format!(
        "{both}\n[[task.bindings]]\nfile='a.rs'\nidentifier='lost'\nreplacement='found'\nscope={{ {scope} }}"
    )
}

pub(super) const SCOPES: [(&str, &str); 2] = [
    ("function='f'", "function f"),
    ("first=2,last=2,before='fn f(){',after='}'", "lines 2-2"),
];
