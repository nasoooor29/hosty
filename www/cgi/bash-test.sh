read -r -n "${CONTENT_LENGTH:-0}" body

printf 'Content-Type: text/plain\n\n'
printf 'bash_method=%s\n' "${REQUEST_METHOD:-}"
printf 'bash_query=%s\n' "${QUERY_STRING:-}"
printf 'bash_body=%s\n' "$body"
