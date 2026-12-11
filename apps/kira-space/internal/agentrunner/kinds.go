package agentrunner

import "github.com/kirathecat/kira-studio/internal/runner/journal"

type journalKind = journal.Kind

const (
	kindOutput = journal.KindOutput
	kindHook   = journal.KindHook
	kindLine   = journal.KindLine
	kindExit   = journal.KindExit
	kindGap    = journal.KindGap
)
