// Package models embeds the trained parameters that ship with the CLI.
package models

import _ "embed"

// ReverseV5 holds the default XMP to NP3 model. See docs/reverse-model.md.
//
//go:embed reverse-v5.bin
var ReverseV5 []byte
