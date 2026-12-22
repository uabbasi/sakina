//! Produce the structural schema. The host also checks byte limits and label safety.
use serde_json::json;
fn main() {
    let label = json!({"type":"string","minLength":1,"maxLength":96,"pattern":r"\S"});
    let schema = json!({
        "$schema":"https://json-schema.org/draft/2020-12/schema",
        "title":"Sakina local module API 1",
        "type":"object","additionalProperties":false,
        "required":["api","id","version","title","cards"],
        "properties":{
            "api":{"const":1},
            "id":{"type":"string","maxLength":96,"pattern":r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$","not":{"pattern":r"^org\.sakina(\.|$)"}},
            "version":{"type":"integer","minimum":1,"maximum":u32::MAX},
            "title":label,
            "cards":{"type":"array","minItems":1,"maxItems":8,"items":{
                "type":"object","additionalProperties":false,"required":["kind","label"],
                "properties":{"kind":{"enum":sakina_modules::SUPPORTED},"label":label}
            }}
        }
    });
    println!("{}", serde_json::to_string_pretty(&schema).unwrap());
}
