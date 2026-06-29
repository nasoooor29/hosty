import os
import sys


body = sys.stdin.read(int(os.environ.get("CONTENT_LENGTH", "0") or "0"))

print("Content-Type: text/plain")
print()
print(f"Method: {os.environ.get('REQUEST_METHOD', '')}")
print(f"Query: {os.environ.get('QUERY_STRING', '')}")
print(body)
