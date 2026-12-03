package repos

// rowScanner is the shared Scan surface of *sql.Row and *sql.Rows, so one scan function serves
// QueryRow and row loops.
type rowScanner interface {
	Scan(dest ...any) error
}
