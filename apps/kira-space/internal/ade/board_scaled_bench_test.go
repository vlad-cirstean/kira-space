package ade

import (
	"context"
	"fmt"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// BenchmarkBoardScaled builds the board after an invalidation with 200 tasks spread over 1 or 50
// repos, one branch per task. Report-only: scale probe, not a regression guard.
func BenchmarkBoardScaled(b *testing.B) {
	for _, repos := range []int{1, 50} {
		b.Run(fmt.Sprintf("repos%d-tasks200", repos), func(b *testing.B) { benchBoardScaled(b, repos, 200) })
	}
}

func benchBoardScaled(b *testing.B, repos, tasks int) {
	var spawns atomic.Int64
	h := newBoardHarnessWith(b, func(r gitclient.Runner) gitclient.Runner { return spawnCounter{r, &spawns} })
	dirs := make([]string, repos)
	for i := range repos {
		_, dir := initQueueRepo(b)
		dirs[i] = dir
		h.addRepo(fmt.Sprintf("r%d", i), dir)
	}
	for t := range tasks {
		ri := t % repos
		name := fmt.Sprintf("feat-%d", t)
		runGitQueue(b, dirs[ri], "checkout", "-q", "-b", name, "main")
		commitFile(b, dirs[ri], fmt.Sprintf("f%d.txt", t), "x\n", name)
		runGitQueue(b, dirs[ri], "checkout", "-q", "main")
		h.addTask(fmt.Sprintf("T%d", t), "task", branchSpec{id: "b" + name, repo: fmt.Sprintf("r%d", ri), name: name, kind: "mine"})
	}
	ctx := context.Background()
	for range 400 {
		board, err := h.board.Board(ctx)
		if err != nil {
			b.Fatal(err)
		}
		checking := false
		for _, br := range board.Branches {
			checking = checking || br.ConflictCheck == conflictChecking
		}
		if !checking {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	spawns.Store(0)
	b.ResetTimer()
	for range b.N {
		h.board.invalidateBoard()
		if _, err := h.board.Board(ctx); err != nil {
			b.Fatal(err)
		}
	}
	b.ReportMetric(float64(spawns.Load())/float64(b.N), "spawns/op")
}
