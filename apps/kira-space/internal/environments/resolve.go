package environments

import (
	"context"
	"errors"
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ReferenceKind classifies one {{name}} reference grammar found.
type ReferenceKind string

const (
	KindResolved ReferenceKind = "resolved"
	KindDeferred ReferenceKind = "deferred"
	KindDynamic  ReferenceKind = "dynamic"
	KindUnknown  ReferenceKind = "unknown"
)

// IsDynamicReference reports a dynamic-shaped name: `$`-prefixed (Postman) or `fake.`-prefixed
// (this app's alias).
func IsDynamicReference(name string) bool {
	return strings.HasPrefix(name, "$") || strings.HasPrefix(name, "fake.")
}

// Reference is one {{name}} reference Resolve found, with its classification.
type Reference struct {
	Name string
	Kind ReferenceKind
	// Pipeline is the transform names, left to right; nil without one, so the shared corpus
	// compares per field.
	Pipeline []string
}

// ParsedReference is the bare name and optional pipeline split out of the text between `{{` and
// `}}`.
type ParsedReference struct {
	// Name is the bare reference name that classification, Names and consumers key on.
	Name string
	// Pipeline is the transform names, left to right.
	Pipeline []string
	// Normalized is `{{name | a | b}}` with single spaces around each `|`; only the masking
	// placeholder.
	Normalized string
}

// ParseReference splits inner text into a name and optional pipeline, all-or-nothing: no `|` is a
// bare name; else every later part must be a known transform, otherwise all of inner is the name,
// so `a|b` resolves and a typo'd `{{token | base46}}` is unknown.
func ParseReference(inner string) ParsedReference {
	if !strings.Contains(inner, "|") {
		return ParsedReference{Name: inner, Normalized: "{{" + inner + "}}"}
	}
	rawSegments := strings.Split(inner, "|")
	segments := make([]string, len(rawSegments))
	for i, s := range rawSegments {
		segments[i] = strings.TrimSpace(s)
	}
	name := segments[0]
	rest := segments[1:]
	allTransforms := true
	for _, seg := range rest {
		if !IsTransformName(seg) {
			allTransforms = false
			break
		}
	}
	if name != "" && allTransforms {
		normalized := "{{" + strings.Join(append([]string{name}, rest...), " | ") + "}}"
		return ParsedReference{Name: name, Pipeline: rest, Normalized: normalized}
	}
	return ParsedReference{Name: inner, Normalized: "{{" + inner + "}}"}
}

// SubstitutionResult is the substituted text and the classified references found.
type SubstitutionResult struct {
	Text string
	Refs []Reference
}

// Resolve runs one pass: a resolved value containing `{{other}}` is not re-expanded, only reported
// KindDeferred (no pipeline), matching stage 2.
func Resolve(text string, values map[string]string, secretNames []string) SubstitutionResult {
	return resolveWithSanitizer(text, values, secretNames, nil, nil)
}

// urlUnsafeReplacer percent-encodes only characters that break url.Parse or the request line,
// leaving `{{`, `}}` and names as typed.
var urlUnsafeReplacer = strings.NewReplacer(
	" ", "%20", "\t", "%09", "\r", "%0D", "\n", "%0A",
	"&", "%26", "#", "%23", "=", "%3D", "|", "%7C",
)

// resolveWithSanitizer is Resolve's body. sanitize applies to spans left literal because nothing
// downstream resolves them: KindUnknown and KindDynamic, never KindDeferred, whose name and
// pipeline a later pass must find. onResolved gets each KindResolved reference's rendered text and
// placeholder, so Resolver.text records the wire text without putting it on a Reference.
func resolveWithSanitizer(text string, values map[string]string, secretNames []string, sanitize func(string) string, onResolved func(ref Reference, rendered, placeholder string)) SubstitutionResult {
	secrets := make(map[string]bool, len(secretNames))
	for _, n := range secretNames {
		secrets[n] = true
	}
	sanitizeOrVerbatim := func(span string) string {
		if sanitize != nil {
			return sanitize(span)
		}
		return span
	}

	refs := []Reference{}
	var out strings.Builder
	i := 0
	for i < len(text) {
		open := strings.Index(text[i:], "{{")
		if open == -1 {
			out.WriteString(text[i:])
			break
		}
		open += i
		closeAt := strings.Index(text[open+2:], "}}")
		if closeAt == -1 {
			out.WriteString(text[i:])
			break
		}
		closeAt += open + 2
		out.WriteString(text[i:open])
		inner := strings.TrimSpace(text[open+2 : closeAt])
		span := text[open : closeAt+2]
		i = closeAt + 2

		if inner == "" {
			out.WriteString(span)
			continue
		}
		parsed := ParseReference(inner)
		written, spanRefs := resolveOneSpan(parsed, span, values, secrets, secretNames, sanitizeOrVerbatim, onResolved)
		refs = append(refs, spanRefs...)
		out.WriteString(written)
	}
	return SubstitutionResult{Text: out.String(), Refs: refs}
}

// resolveOneSpan resolves one `{{...}}` occurrence; split out to stay under the gocognit threshold.
func resolveOneSpan(
	parsed ParsedReference,
	span string,
	values map[string]string,
	secrets map[string]bool,
	secretNames []string,
	sanitizeOrVerbatim func(string) string,
	onResolved func(ref Reference, rendered, placeholder string),
) (string, []Reference) {
	name := parsed.Name
	pipeline := parsed.Pipeline

	switch {
	case IsDynamicReference(name):
		// Go never generates a dynamic value (generators are JS-only): leave the reference verbatim
		// with its pipeline untouched.
		ref := Reference{Name: name, Kind: KindDynamic, Pipeline: pipeline}
		return sanitizeOrVerbatim(span), []Reference{ref}
	case secrets[name]:
		// Never sanitized or transformed here: stage 2 (Resolver.text) finds this exact span and
		// applies its pipeline.
		ref := Reference{Name: name, Kind: KindDeferred, Pipeline: pipeline}
		return span, []Reference{ref}
	default:
		return resolvePlainOrUnknown(parsed, span, values, secrets, secretNames, sanitizeOrVerbatim, onResolved)
	}
}

// resolvePlainOrUnknown handles names that are neither a dynamic generator nor a secret: look up in
// values, else unknown.
func resolvePlainOrUnknown(
	parsed ParsedReference,
	span string,
	values map[string]string,
	secrets map[string]bool,
	secretNames []string,
	sanitizeOrVerbatim func(string) string,
	onResolved func(ref Reference, rendered, placeholder string),
) (string, []Reference) {
	name := parsed.Name
	pipeline := parsed.Pipeline

	value, ok := values[name]
	if !ok {
		ref := Reference{Name: name, Kind: KindUnknown, Pipeline: pipeline}
		return sanitizeOrVerbatim(span), []Reference{ref}
	}

	rendered, applyOk := ApplyPipeline(pipeline, value)
	if !applyOk {
		// A transform that cannot be applied leaves the span verbatim and the reference unknown.
		ref := Reference{Name: name, Kind: KindUnknown, Pipeline: pipeline}
		return sanitizeOrVerbatim(span), []Reference{ref}
	}

	ref := Reference{Name: name, Kind: KindResolved, Pipeline: pipeline}
	if onResolved != nil {
		onResolved(ref, rendered, parsed.Normalized)
	}
	refs := append([]Reference{ref}, nestedDeferredSecretRefs(value, pipeline, secrets, secretNames)...)
	return rendered, refs
}

// nestedDeferredSecretRefs: a plain value may contain a `{{secretName}}` span that stage 2 rescans,
// so callers revealing from refs alone must know it. Only without a pipeline; classification only,
// so a nested plain reference stays unknown.
func nestedDeferredSecretRefs(value string, pipeline []string, secrets map[string]bool, secretNames []string) []Reference {
	if len(pipeline) != 0 || len(secrets) == 0 || !strings.Contains(value, "{{") {
		return nil
	}
	nested := resolveWithSanitizer(value, nil, secretNames, nil, nil)
	var out []Reference
	for _, nref := range nested.Refs {
		if nref.Kind == KindDeferred {
			out = append(out, nref)
		}
	}
	return out
}

// unresolvedNames lists, first-seen, every referenced name in fields that is not a key of secrets.
func unresolvedNames(fields []string, secrets map[string]struct{}) []string {
	seen := map[string]bool{}
	var out []string
	for _, f := range fields {
		for _, n := range Names(f) {
			if _, ok := secrets[n]; ok || seen[n] {
				continue
			}
			seen[n] = true
			out = append(out, n)
		}
	}
	return out
}

// Names returns every distinct {{name}} reference in text, first-seen, with no lookup.
func Names(text string) []string {
	seen := map[string]bool{}
	out := []string{}
	i := 0
	for i < len(text) {
		open := strings.Index(text[i:], "{{")
		if open == -1 {
			break
		}
		open += i
		closeAt := strings.Index(text[open+2:], "}}")
		if closeAt == -1 {
			break
		}
		closeAt += open + 2
		inner := strings.TrimSpace(text[open+2 : closeAt])
		i = closeAt + 2
		if inner == "" {
			continue
		}
		name := ParseReference(inner).Name
		if seen[name] {
			continue
		}
		seen[name] = true
		out = append(out, name)
	}
	return out
}

// referencedFields lists the fields ResolveRequest walks; stage 1 resolved their non-secret
// references, so any left names a secret or nothing.
func referencedFields(url string, headers []httpclient.Header, body httpclient.Body) []string {
	fields := []string{url}
	for _, h := range headers {
		fields = append(fields, h.Name, h.Value)
	}
	switch body.Mode {
	case string(httpclient.BodyRaw):
		fields = append(fields, body.Raw)
	case string(httpclient.BodyCode):
		fields = append(fields, body.Code)
	case string(httpclient.BodyURLEncoded):
		for _, f := range body.URLEncoded {
			fields = append(fields, f.Name, f.Value)
		}
	case string(httpclient.BodyFormData):
		for _, f := range body.FormData {
			fields = append(fields, f.Name, f.ContentType)
			if f.Kind == "text" {
				fields = append(fields, f.Value)
			}
			// A form-data file row's path is never substituted, so it is not walked.
		}
	}
	return fields
}

// Resolver is the reusable half of stage 2: fetch each secret in one scope once, then substitute
// and track use.
type Resolver struct {
	refs         map[string]secretRef // secret variable name to its namespaced secret
	src          configfs.SecretSource
	secretValues map[string]string
	used         []UsedSecret
	usedSeen     map[string]bool
	err          error
}

// UsedSecret is one substituted secret span: Rendered is the text written into the request,
// Placeholder what it masks back to.
type UsedSecret struct {
	// Name is the secret's variable name, for the Debug log and counting distinct secrets.
	Name string
	// Rendered is the exact wire text (plaintext, or transformed with a pipeline), taken from
	// onResolved so masking and wire share one source.
	Rendered string
	// Placeholder is ParseReference's Normalized span, what Rendered is masked back to.
	Placeholder string
}

// NewResolver names every secret variable reachable from the scope (environment over collection);
// a value opens only when text references it. environmentID is the environment active for the
// caller, which the collection's binding then accepts, ignores or replaces. A higher layer's secret
// shadows a lower one of the same name, set or not.
func (s *Service) NewResolver(collectionID, environmentID string) (*Resolver, error) {
	envID, err := s.environmentFor(collectionID, environmentID)
	if err != nil {
		return nil, err
	}
	vars, err := s.Effective(collectionID, envID)
	if err != nil {
		return nil, err
	}
	src := layeredSource{
		SecretOwner:           s.deps.EnvSecrets.Snapshot(),
		CollectionSecretOwner: s.deps.CollSecrets.Snapshot(),
	}
	return &Resolver{refs: secretRefs(vars), src: src, secretValues: map[string]string{}, usedSeen: map[string]bool{}}, nil
}

// layeredSource routes a secret to its namespace's snapshot.
type layeredSource map[string]configfs.SecretSource

func (l layeredSource) Secret(ctx context.Context, ns, name string) (string, error) {
	src, ok := l[ns]
	if !ok {
		return "", configfs.ErrSecretMissing
	}
	return src.Secret(ctx, "", name)
}

// NewResolverFor is NewResolver over an explicit variable-to-secret map and source, for callers not
// reading the variable rows.
func NewResolverFor(refs map[string]string, src configfs.SecretSource) *Resolver {
	named := make(map[string]secretRef, len(refs))
	for k, v := range refs {
		named[k] = secretRef{name: v}
	}
	return &Resolver{refs: named, src: src, secretValues: map[string]string{}, usedSeen: map[string]bool{}}
}

func (r *Resolver) refNames() map[string]struct{} {
	out := make(map[string]struct{}, len(r.refs))
	for k := range r.refs {
		out[k] = struct{}{}
	}
	return out
}

// Any reports whether this scope has any secret; false lets a caller skip walking its fields.
func (r *Resolver) Any() bool {
	return len(r.refs) > 0
}

// Err is the first referenced secret that is unset or unreadable; the send must fail with it, never
// leaving the reference literal.
func (r *Resolver) Err() error { return r.err }

// Text resolves every {{name}} naming one of this scope's secrets and records it in Used(); an
// unset or unreadable secret sets Err().
func (r *Resolver) Text(text string) string {
	return r.text(text, nil)
}

// URLText is Text for the URL field: an unknown span stays verbatim but injects no raw space, &, #
// or =.
func (r *Resolver) URLText(text string) string {
	return r.text(text, urlUnsafeReplacer.Replace)
}

// load opens each referenced secret once.
func (r *Resolver) load(text string) {
	for _, name := range Names(text) {
		sr, ok := r.refs[name]
		if !ok {
			continue
		}
		ref := sr.name
		if _, done := r.secretValues[name]; done {
			continue
		}
		v, err := r.src.Secret(context.Background(), sr.namespace, ref)
		switch {
		case err == nil:
			r.secretValues[name] = v
		case r.err != nil:
		case errors.Is(err, configfs.ErrSecretMissing):
			r.err = ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.apiFiles.secretUnset.body", map[string]string{"name": ref})
		default:
			slog.Warn("an api secret could not be read", "scope", "environments", "name", ref, "err", err)
			r.err = ipcerr.T(ipcerr.CodeSecretStore, "backend.studio.apiFiles.secretUnreadable.body", map[string]string{"name": ref})
		}
	}
}

func (r *Resolver) text(text string, sanitize func(string) string) string {
	// Rendered text and placeholder arrive via onResolved, never a Reference field: References go
	// outward and must not carry a secret's rendered form.
	onResolved := func(ref Reference, rendered, placeholder string) {
		key := ref.Name + "\x00" + placeholder
		if r.usedSeen[key] {
			return
		}
		r.usedSeen[key] = true
		r.used = append(r.used, UsedSecret{Name: ref.Name, Rendered: rendered, Placeholder: placeholder})
	}
	r.load(text)
	result := resolveWithSanitizer(text, r.secretValues, nil, sanitize, onResolved)
	return result.Text
}

// Used is every substituted secret span, one entry per distinct (Name, Placeholder), so
// Replacer leaves no plaintext or piped form unmasked; nil if none.
func (r *Resolver) Used() []UsedSecret {
	if len(r.used) == 0 {
		return nil
	}
	return r.used
}

// ResolveRequest is stage 2, called from bridge/http.go strictly after op.SetCommand: resolved
// values must never feed anything logged or persisted. A missing secret reference fails the send
// listing names; an unset or unreadable secret fails it naming the secret.
func (s *Service) ResolveRequest(
	url string, headers []httpclient.Header, body httpclient.Body, collectionID, environmentID string,
) (string, []httpclient.Header, httpclient.Body, []UsedSecret, error) {
	hasAnyReference := false
	for _, field := range referencedFields(url, headers, body) {
		if len(Names(field)) > 0 {
			hasAnyReference = true
			break
		}
	}
	if !hasAnyReference {
		return url, headers, body, nil, nil
	}

	resolver, err := s.NewResolver(collectionID, environmentID)
	if err != nil {
		return url, headers, body, nil, err
	}
	// The renderer already resolved plain and dynamic references, so a name outside this scope's
	// secrets has no value: send nothing rather than literal {{name}}.
	if names := unresolvedNames(referencedFields(url, headers, body), resolver.refNames()); len(names) > 0 {
		return url, headers, body, nil, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.http.unresolvedVariables.body",
			map[string]string{"names": strings.Join(names, ", ")})
	}
	if !resolver.Any() {
		return url, headers, body, nil, nil
	}

	resolvedURL := resolver.URLText(url)
	resolvedHeaders := make([]httpclient.Header, len(headers))
	for i, h := range headers {
		resolvedHeaders[i] = httpclient.Header{Name: resolver.Text(h.Name), Value: resolver.Text(h.Value)}
	}

	resolvedBody := body
	switch body.Mode {
	case string(httpclient.BodyRaw):
		resolvedBody.Raw = resolver.Text(body.Raw)
	case string(httpclient.BodyCode):
		resolvedBody.Code = resolver.Text(body.Code)
	case string(httpclient.BodyURLEncoded):
		fields := make([]httpclient.Field, len(body.URLEncoded))
		for i, f := range body.URLEncoded {
			fields[i] = httpclient.Field{Name: resolver.Text(f.Name), Value: resolver.Text(f.Value)}
		}
		resolvedBody.URLEncoded = fields
	case string(httpclient.BodyFormData):
		fields := make([]httpclient.FormField, len(body.FormData))
		for i, f := range body.FormData {
			out := f
			out.Name = resolver.Text(f.Name)
			out.ContentType = resolver.Text(f.ContentType)
			if f.Kind == "text" {
				out.Value = resolver.Text(f.Value)
			}
			// A form-data file row's path is never substituted.
			fields[i] = out
		}
		resolvedBody.FormData = fields
	}

	if err := resolver.Err(); err != nil {
		return url, headers, body, nil, err
	}
	used := resolver.Used()
	// Only the count and names of resolved secrets (a plain and piped use is one name), never
	// values, only at Debug.
	if len(used) > 0 {
		seenNames := make(map[string]bool, len(used))
		names := make([]string, 0, len(used))
		for _, u := range used {
			if seenNames[u.Name] {
				continue
			}
			seenNames[u.Name] = true
			names = append(names, u.Name)
		}
		slog.Debug("resolved secret references for a send", "scope", "environments", "count", len(names), "names", names)
	}

	return resolvedURL, resolvedHeaders, resolvedBody, used, nil
}
