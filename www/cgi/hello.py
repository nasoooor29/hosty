#!/usr/bin/env python3
import os
import sys

# Read body from stdin
body_input = ""
content_length = os.environ.get("CONTENT_LENGTH", "0")
if content_length and int(content_length) > 0:
    body_input = sys.stdin.read(int(content_length))

method = os.environ.get("REQUEST_METHOD", "GET")
query = os.environ.get("QUERY_STRING", "")

html = f"""<html>
<head><title>CGI Test</title></head>
<body>
<h1>CGI Script Output</h1>
<p>Method: {method}</p>
<p>Query String: {query}</p>
<p>Body: {body_input}</p>
<p>Python Version: {sys.version}</p>
</body>
</html>"""

print(f"Content-Type: text/html")
print(f"Content-Length: {len(html)}")
print()
print(html)
