// Package sqlb builds the app's SQL for one runtime dialect and runs it. It wraps
// github.com/huandu/go-sqlbuilder; repos keep database/sql scanning.
package sqlb

import "github.com/huandu/go-sqlbuilder"

type Dialect struct{ flavor sqlbuilder.Flavor }

var SQLite = Dialect{flavor: sqlbuilder.SQLite}

func (d Dialect) fl() sqlbuilder.Flavor {
	if d.flavor == 0 {
		return sqlbuilder.SQLite
	}
	return d.flavor
}

func (d Dialect) sqlite() bool { return d.fl() == sqlbuilder.SQLite }

func (d Dialect) Select(cols ...string) *sqlbuilder.SelectBuilder {
	return d.fl().NewSelectBuilder().Select(cols...)
}

func (d Dialect) InsertInto(table string) *sqlbuilder.InsertBuilder {
	return d.fl().NewInsertBuilder().InsertInto(table)
}

func (d Dialect) InsertIgnoreInto(table string) *sqlbuilder.InsertBuilder {
	return d.fl().NewInsertBuilder().InsertIgnoreInto(table)
}

func (d Dialect) Update(table string) *sqlbuilder.UpdateBuilder {
	return d.fl().NewUpdateBuilder().Update(table)
}

func (d Dialect) DeleteFrom(table string) *sqlbuilder.DeleteBuilder {
	return d.fl().NewDeleteBuilder().DeleteFrom(table)
}
