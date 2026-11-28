import json
import sys

data = json.load(sys.stdin)
print(json.dumps({"valid": data.get("total", 0) > 0}))
