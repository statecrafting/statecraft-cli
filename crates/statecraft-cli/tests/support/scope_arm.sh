  'scope evaluate --repo '*' --scope - --json')
    # Spec 128: the run's spec owns every path but these. `theirs/` is another
    # spec's; `nobodys/`, a spec's text and a derived shard are nobody's; and
    # `claimed/` is the run's spec's only in a tree that carries it.
    if [ -f "$here/scope-refusal" ]; then /bin/cat > /dev/null; /bin/cat "$here/scope-refusal"; exit 1; fi
    doc="$(/bin/cat)"
    own="$(printf '%s' "$doc" | /usr/bin/sed 's/.*"ownSpec":"\([^"]*\)".*/\1/')"
    if [ -d "$4/claimed" ]; then claimed="\"$own\""; else claimed=""; fi
    entries="$(printf '%s' "$doc" | /usr/bin/sed -e 's/.*"mutable":\[\([^]]*\)\].*/\1/' \
      -e 's/"\([^"]*\)"/{"path":"\1","role":"mutable","owners":[@]}/g' \
      -e 's|\("path":"theirs/[^"]*","role":"mutable","owners":\)\[@\]|\1["063-land-verbs"]|g' \
      -e 's|\("path":"nobodys/[^"]*","role":"mutable","owners":\)\[@\]|\1[]|g' \
      -e 's|\("path":"specs/[^"]*/spec.md","role":"mutable","owners":\)\[@\]|\1[]|g' \
      -e 's|\("path":".statecraft/derived/[^"]*","role":"mutable","owners":\)\[@\]|\1[]|g' \
      -e 's|\("path":"claimed/[^"]*","role":"mutable","owners":\)\[@\]|\1['"$claimed"']|g' \
      -e "s|\[@\]|[\"$own\"]|g")"
    printf '{"schemaVersion":"0.13.0","ownSpec":"%s","indexHash":"stub-index","entries":[%s],"findings":[]}' "$own" "$entries" ;;
