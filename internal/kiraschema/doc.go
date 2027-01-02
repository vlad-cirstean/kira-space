// Package kiraschema holds the table and column names of kira.db and data.db as Go identifiers;
// TestKiraSchemaGenerated regenerates kiraschema_gen.go from data.db's steps and kira.db's golden schema.
package kiraschema

//go:generate go test ../../apps/kira-space/internal/datastore -run TestKiraSchemaGenerated -update
