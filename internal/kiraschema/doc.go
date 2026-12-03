// Package kiraschema holds kira.db's table and column names as Go identifiers;
// TestKiraSchemaGenerated regenerates kiraschema_gen.go from a freshly migrated database.
package kiraschema

//go:generate go test ../../apps/kira-space/internal/storage -run "TestKiraSchema|TestSchemaSnapshot" -update
