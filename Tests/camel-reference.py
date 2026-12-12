"""Generate synthetic reference decisions using the original CaMeL RelationshipStore."""
import json
import sys
import textwrap
import types
from pathlib import Path

# Load the two original modules without importing unrelated planner/LLM dependencies.
package = types.ModuleType("camel")
package.__path__ = [str(Path(sys.argv[1]) / "camel")]
sys.modules["camel"] = package
from camel.authorization import AccessRequest, ExecutionContext, Principal, RelationshipStore, ResourceRef

queries = RelationshipStore._can_view_locked.__code__.co_consts
assert any(isinstance(q, str) and textwrap.dedent(q).strip() == sys.argv[2] for q in queries), \
    "The native direct-reader SQL differs from the upstream module"

context = ExecutionContext(tenant="sakina", actor="reviewer")
store = RelationshipStore(":memory:", store_id="review")
question, excerpt, account = "What's due?", "Café\0 closes at six.", "example-account"
endpoint = "https://api.openai.com/v1/responses#"
for document in ("question:" + question, "excerpt:" + excerpt):
    store.grant_viewer_to_user(tenant="sakina", kind="document", object_id=document, user=endpoint + account)

decisions = []
for q, e, a in [(question, excerpt, account), (question + "?", excerpt, account),
                (question, excerpt + "!", account), (question, excerpt, account + "-other"),
                (excerpt, question, account)]:
    resources = tuple(ResourceRef("sakina", "document", value) for value in ("question:" + q, "excerpt:" + e))
    request = AccessRequest(resources, (Principal("user", "sakina", endpoint + a),))
    allowed = store.authorize_call(context=context, request=request).allowed
    decisions.append(dict(question=q, excerpt=e, account=a, allowed=allowed))
print(json.dumps(decisions))
