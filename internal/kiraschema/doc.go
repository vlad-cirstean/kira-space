// Package kiraschema holds kira.db's table and column names as Go identifiers;
// TestKiraSchemaGenerated regenerates kiraschema_gen.go from kira.db's golden schema.
package kiraschema

//go:generate go test ../../apps/kira-space/internal/datastore -run TestKiraSchemaGenerated -update
