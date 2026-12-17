<script setup lang="ts">
import { formatClock, SOURCE_LABELS } from '@/format'
import type { JournalEntry } from '@/types'

defineProps<{ entries: JournalEntry[] }>()

function tone(entry: JournalEntry) {
  if (entry.kind === 'connection') return 'tone-ok'
  return entry.source === 'remote' ? 'tone-accent' : 'tone-muted'
}
</script>

<template>
  <section class="card journal" data-testid="activity-log" aria-labelledby="journal-title">
    <div class="card-head">
      <h2 id="journal-title" class="card-title">Journal d'activité</h2>
      <span class="card-meta">temps réel via /ws/app</span>
    </div>
    <p v-if="entries.length === 0" class="empty">Aucune activité pour le moment.</p>
    <ol v-else class="entries">
      <li v-for="(entry, i) in entries" :key="`${entry.at}-${i}`" class="entry" data-testid="journal-entry">
        <time class="time" :datetime="entry.at">{{ formatClock(entry.at) }}</time>
        <span class="source" :class="tone(entry)" :title="entry.user ? `App web — ${entry.user}` : undefined">{{
          entry.user ?? SOURCE_LABELS[entry.source]
        }}</span>
        <span class="message">{{ entry.message }}</span>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.entries {
  margin: 0;
  padding: 0;
  list-style: none;
}

.entry {
  display: grid;
  grid-template-columns: 78px 104px minmax(0, 1fr);
  align-items: center;
  gap: 0 18px;
  min-height: 36px;
  border-bottom: 1px solid var(--line);
}

.entry:last-child {
  border-bottom: 0;
}

.time {
  color: var(--muted);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.source {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 22px;
  border-radius: 6px;
  background: #f2f3f8;
  font-size: 11px;
  font-weight: 700;
  white-space: nowrap;
}

.tone-accent {
  color: var(--accent);
}

.tone-muted {
  color: var(--muted);
}

.tone-ok {
  color: var(--ok);
}

.message {
  font-size: 13px;
  overflow-wrap: anywhere;
}

.empty {
  margin: 0;
  color: var(--muted);
}

@media (max-width: 640px) {
  .entry {
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas: 'time source' 'message message';
    gap: 4px 12px;
    padding: 8px 0;
  }

  .time {
    grid-area: time;
  }

  .source {
    grid-area: source;
    justify-self: start;
    padding: 0 8px;
  }

  .message {
    grid-area: message;
  }
}
</style>
