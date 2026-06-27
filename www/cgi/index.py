import os
import sys


body = sys.stdin.read(int(os.environ.get("CONTENT_LENGTH", "0") or "0"))

print("Content-Type: text/plain")
print()
print(f"method={os.environ.get('REQUEST_METHOD', '')}")
print(f"query={os.environ.get('QUERY_STRING', '')}")
print(f"body={body}")
