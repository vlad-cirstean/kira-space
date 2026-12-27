//! Go writes a nil list as `null`, inside a map too.

use kira_wire::adewire::RequiredService;
use serde_json::json;

#[test]
fn a_null_list_in_a_map_reads_as_empty() {
    let service: RequiredService = kira_wire::decode(json!({
        "codeRepoId": "", "branchId": "", "script": "", "scriptId": "", "state": "", "runId": "",
        "problem": "", "params": { "a": null, "b": ["x"] },
    }))
    .expect("decodes");
    assert_eq!(service.params["a"], Vec::<String>::new());
    assert_eq!(service.params["b"], ["x"]);
}
