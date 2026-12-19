// Command gen-rust-wire generates app-desktop/crates/acmd-wire/src/wire_gen.rs
// from internal/catalog/testdata/catalog.schema.json.
//
// Run from the repository root:
//
//	go run ./scripts/gen-rust-wire
//	go run ./scripts/gen-rust-wire --check
package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
)

type schemaDoc struct {
	Proto struct {
		Min int `json:"min"`
		Max int `json:"max"`
	} `json:"proto"`
	Ops  []opDoc                    `json:"ops"`
	Defs map[string]json.RawMessage `json:"$defs"`
}

type opDoc struct {
	Name        string `json:"name"`
	Description string `json:"description"`
	Scope       string `json:"scope"`
	Kind        string `json:"kind"`
	HostOnly    bool   `json:"host_only"`
	NeedsSess   bool   `json:"needs_sessions"`
	Stream      bool   `json:"stream"`
	Retryable   bool   `json:"retryable"`
	Transport   struct {
		Op   string `json:"op"`
		Kind string `json:"kind"`
	} `json:"transport"`
}

type schemaNode struct {
	Any                  bool
	Ref                  string
	Type                 string
	Format               string
	Required             []string
	Properties           map[string]*schemaNode
	Items                *schemaNode
	AdditionalProperties *schemaNode
}

func parseNode(raw json.RawMessage) (*schemaNode, error) {
	trimmed := bytes.TrimSpace(raw)
	if len(trimmed) == 0 || bytes.Equal(trimmed, []byte("true")) {
		return &schemaNode{Any: true}, nil
	}
	if bytes.Equal(trimmed, []byte("false")) {
		return &schemaNode{Any: true}, nil
	}
	var obj struct {
		Ref                  string                     `json:"$ref"`
		Type                 string                     `json:"type"`
		Format               string                     `json:"format"`
		Required             []string                   `json:"required"`
		Properties           map[string]json.RawMessage `json:"properties"`
		Items                json.RawMessage            `json:"items"`
		AdditionalProperties json.RawMessage            `json:"additionalProperties"`
	}
	if err := json.Unmarshal(trimmed, &obj); err != nil {
		return nil, err
	}
	n := &schemaNode{
		Ref:      obj.Ref,
		Type:     obj.Type,
		Format:   obj.Format,
		Required: obj.Required,
	}
	if len(obj.Properties) > 0 {
		n.Properties = make(map[string]*schemaNode, len(obj.Properties))
		for k, v := range obj.Properties {
			child, err := parseNode(v)
			if err != nil {
				return nil, fmt.Errorf("property %s: %w", k, err)
			}
			n.Properties[k] = child
		}
	}
	if len(obj.Items) > 0 {
		child, err := parseNode(obj.Items)
		if err != nil {
			return nil, fmt.Errorf("items: %w", err)
		}
		n.Items = child
	}
	if len(obj.AdditionalProperties) > 0 {
		ap := bytes.TrimSpace(obj.AdditionalProperties)
		if !bytes.Equal(ap, []byte("false")) && !bytes.Equal(ap, []byte("true")) {
			child, err := parseNode(ap)
			if err != nil {
				return nil, fmt.Errorf("additionalProperties: %w", err)
			}
			n.AdditionalProperties = child
		}
	}
	return n, nil
}

var rustKeywords = map[string]bool{
	"as": true, "async": true, "await": true, "break": true, "const": true,
	"continue": true, "crate": true, "dyn": true, "else": true, "enum": true,
	"extern": true, "false": true, "fn": true, "for": true, "if": true,
	"impl": true, "in": true, "let": true, "loop": true, "match": true,
	"mod": true, "move": true, "mut": true, "pub": true, "ref": true,
	"return": true, "self": true, "Self": true, "static": true, "struct": true,
	"super": true, "trait": true, "true": true, "type": true, "unsafe": true,
	"use": true, "where": true, "while": true, "box": true, "try": true,
}

func rustFieldIdent(jsonName string) (ident string, needsRename bool) {
	if rustKeywords[jsonName] {
		return "r#" + jsonName, true
	}
	return jsonName, false
}

func opConstName(op string) string {
	var b strings.Builder
	b.WriteString("OP_")
	for _, r := range op {
		switch {
		case r >= 'a' && r <= 'z':
			b.WriteRune(r - 'a' + 'A')
		case (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9'):
			b.WriteRune(r)
		default:
			b.WriteByte('_')
		}
	}
	return b.String()
}

func main() {
	check := len(os.Args) > 1 && os.Args[1] == "--check"

	schemaPath := filepath.Join("internal", "catalog", "testdata", "catalog.schema.json")
	outPath := filepath.Join("app-desktop", "crates", "acmd-wire", "src", "wire_gen.rs")

	raw, err := os.ReadFile(schemaPath) // #nosec G304 -- fixed repo-relative catalog schema path
	if err != nil {
		fmt.Fprintf(os.Stderr, "gen-rust-wire: read %s: %v\n", schemaPath, err)
		os.Exit(1)
	}
	var doc schemaDoc
	if err := json.Unmarshal(raw, &doc); err != nil {
		fmt.Fprintf(os.Stderr, "gen-rust-wire: parse %s: %v\n", schemaPath, err)
		os.Exit(1)
	}

	defs := make(map[string]*schemaNode, len(doc.Defs))
	for full, rawDef := range doc.Defs {
		n, err := parseNode(rawDef)
		if err != nil {
			fmt.Fprintf(os.Stderr, "gen-rust-wire: def %s: %v\n", full, err)
			os.Exit(1)
		}
		defs[full] = n
	}

	// Match app-web/scripts/gen-wire.mjs naming: ipc.Session -> Session;
	// another package prefixes its name when ipc has the same short name.
	ipcNames := map[string]bool{}
	for full := range defs {
		pkg, name, ok := strings.Cut(full, ".")
		if ok && pkg == "ipc" {
			ipcNames[name] = true
		}
	}
	typeName := func(full string) string {
		if full == "ipc.Set" {
			return "SessionSet"
		}
		pkg, name, ok := strings.Cut(full, ".")
		if ok && pkg != "ipc" && ipcNames[name] {
			return strings.ToUpper(pkg[:1]) + pkg[1:] + name
		}
		return name
	}

	// Detect direct struct reference cycles so recursive fields are Box<T>.
	directRefs := make(map[string][]string, len(defs))
	for full, n := range defs {
		for _, prop := range n.Properties {
			if prop.Ref != "" {
				target := strings.TrimPrefix(prop.Ref, "#/$defs/")
				directRefs[full] = append(directRefs[full], target)
			}
		}
	}
	hasCycle := func(start string) bool {
		seen := map[string]bool{}
		stack := []string{start}
		for len(stack) > 0 {
			cur := stack[len(stack)-1]
			stack = stack[:len(stack)-1]
			for _, nxt := range directRefs[cur] {
				if nxt == start {
					return true
				}
				if !seen[nxt] {
					seen[nxt] = true
					stack = append(stack, nxt)
				}
			}
		}
		return false
	}
	cyclic := map[string]bool{}
	for full := range defs {
		if hasCycle(full) {
			cyclic[full] = true
		}
	}

	var rustType func(n *schemaNode, boxDirectRef bool) string
	rustType = func(n *schemaNode, boxDirectRef bool) string {
		if n == nil || n.Any {
			return "serde_json::Value"
		}
		if n.Ref != "" {
			target := strings.TrimPrefix(n.Ref, "#/$defs/")
			name := typeName(target)
			if boxDirectRef {
				return "Box<" + name + ">"
			}
			return name
		}
		switch n.Type {
		case "string":
			return "String"
		case "integer":
			return "i64"
		case "number":
			return "f64"
		case "boolean":
			return "bool"
		case "array":
			return "Vec<" + rustType(n.Items, false) + ">"
		case "object":
			if n.AdditionalProperties != nil {
				return "BTreeMap<String, " + rustType(n.AdditionalProperties, false) + ">"
			}
			return "BTreeMap<String, serde_json::Value>"
		default:
			return "serde_json::Value"
		}
	}

	var out bytes.Buffer
	out.WriteString("// Generated by scripts/gen-rust-wire from internal/catalog/testdata/catalog.schema.json.\n")
	out.WriteString("// Do not edit by hand: run `go run ./scripts/gen-rust-wire`.\n\n")
	out.WriteString("#![allow(clippy::struct_excessive_bools, dead_code)]\n\n")
	out.WriteString("use std::collections::BTreeMap;\n")
	out.WriteString("use serde::{Deserialize, Serialize};\n\n")
	fmt.Fprintf(&out, "pub const PROTO_MIN: i64 = %d;\n", doc.Proto.Min)
	fmt.Fprintf(&out, "pub const PROTO: i64 = %d;\n\n", doc.Proto.Max)

	defKeys := make([]string, 0, len(defs))
	for k := range defs {
		defKeys = append(defKeys, k)
	}
	slices.Sort(defKeys)

	for _, full := range defKeys {
		n := defs[full]
		name := typeName(full)
		req := map[string]bool{}
		for _, r := range n.Required {
			req[r] = true
		}

		propKeys := make([]string, 0, len(n.Properties))
		for pk := range n.Properties {
			propKeys = append(propKeys, pk)
		}
		slices.Sort(propKeys)

		fmt.Fprintf(&out, "#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]\n")
		fmt.Fprintf(&out, "pub struct %s {\n", name)
		for _, pk := range propKeys {
			pv := n.Properties[pk]
			ident, needsRename := rustFieldIdent(pk)
			// Go omits zero times (omitzero) and optional fields (omitempty).
			// Required primitive/collection fields keep #[serde(default)] so omitted
			// zero values deserialize cleanly; optional fields become Option<T>.
			isRequired := req[pk] && pv.Format != "date-time"
			boxRef := pv.Ref != "" && cyclic[strings.TrimPrefix(pv.Ref, "#/$defs/")] && cyclic[full]

			var attrs []string
			if needsRename {
				attrs = append(attrs, fmt.Sprintf("rename = %q", pk))
			}

			if !isRequired {
				attrs = append(attrs, "default", `skip_serializing_if = "Option::is_none"`)
				if len(attrs) > 0 {
					fmt.Fprintf(&out, "    #[serde(%s)]\n", strings.Join(attrs, ", "))
				}
				fmt.Fprintf(&out, "    pub %s: Option<%s>,\n", ident, rustType(pv, boxRef))
			} else {
				attrs = append(attrs, "default")
				if len(attrs) > 0 {
					fmt.Fprintf(&out, "    #[serde(%s)]\n", strings.Join(attrs, ", "))
				}
				fmt.Fprintf(&out, "    pub %s: %s,\n", ident, rustType(pv, boxRef))
			}
		}
		out.WriteString("}\n\n")
	}

	// Emit Op metadata table and constants.
	ops := slices.Clone(doc.Ops)
	slices.SortFunc(ops, func(a, b opDoc) int { return strings.Compare(a.Name, b.Name) })

	for _, op := range ops {
		fmt.Fprintf(&out, "pub const %s: &str = %q;\n", opConstName(op.Name), op.Name)
	}
	out.WriteString("\n/// Static metadata for a daemon op from the op catalog.\n")
	out.WriteString("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\n")
	out.WriteString("pub struct OpMeta {\n")
	out.WriteString("    pub name: &'static str,\n")
	out.WriteString("    pub transport_op: &'static str,\n")
	out.WriteString("    pub mutation_kind: Option<&'static str>,\n")
	out.WriteString("    pub scope: &'static str,\n")
	out.WriteString("    pub host_only: bool,\n")
	out.WriteString("    pub needs_sessions: bool,\n")
	out.WriteString("    pub stream: bool,\n")
	out.WriteString("    pub retryable: bool,\n")
	out.WriteString("}\n\n")

	out.WriteString("pub const OPS: &[OpMeta] = &[\n")
	for _, op := range ops {
		mutKind := "None"
		if op.Transport.Kind != "" {
			mutKind = fmt.Sprintf("Some(%q)", op.Transport.Kind)
		}
		fmt.Fprintf(&out, "    OpMeta { name: %q, transport_op: %q, mutation_kind: %s, scope: %q, host_only: %t, needs_sessions: %t, stream: %t, retryable: %t },\n",
			op.Name, op.Transport.Op, mutKind, op.Scope, op.HostOnly, op.NeedsSess, op.Stream, op.Retryable)
	}
	out.WriteString("];\n\n")

	out.WriteString("/// Returns the catalog metadata for `name`, if known.\n")
	out.WriteString("#[must_use]\n")
	out.WriteString("pub fn op_meta(name: &str) -> Option<&'static OpMeta> {\n")
	out.WriteString("    OPS.binary_search_by_key(&name, |m| m.name).ok().map(|i| &OPS[i])\n")
	out.WriteString("}\n\n")

	out.WriteString("/// Returns true when `name` is sent inside an `op: \"mutate\"` envelope.\n")
	out.WriteString("#[must_use]\n")
	out.WriteString("pub fn is_mutation(name: &str) -> bool {\n")
	out.WriteString("    op_meta(name).is_some_and(|m| m.mutation_kind.is_some())\n")
	out.WriteString("}\n")

	if check {
		have, err := os.ReadFile(outPath) // #nosec G304 -- fixed repo-relative output path
		if err != nil && !errors.Is(err, os.ErrNotExist) {
			fmt.Fprintf(os.Stderr, "gen-rust-wire: read %s: %v\n", outPath, err)
			os.Exit(1)
		}
		if !bytes.Equal(have, out.Bytes()) {
			fmt.Fprintf(os.Stderr, "%s is out of date: run `go run ./scripts/gen-rust-wire`\n", outPath)
			os.Exit(1)
		}
		return
	}

	if err := os.MkdirAll(filepath.Dir(outPath), 0o750); err != nil {
		fmt.Fprintf(os.Stderr, "gen-rust-wire: mkdir: %v\n", err)
		os.Exit(1)
	}
	if err := os.WriteFile(outPath, out.Bytes(), 0o600); err != nil {
		fmt.Fprintf(os.Stderr, "gen-rust-wire: write %s: %v\n", outPath, err)
		os.Exit(1)
	}
}
