<script lang="ts">
  import type { KnowledgeCategory, KnowledgeDocument, KnowledgeInput } from '../lib/types';

  interface Props {
    client: {
      listKnowledge: () => Promise<KnowledgeDocument[]>;
      saveKnowledge: (input: KnowledgeInput) => Promise<[KnowledgeDocument, boolean]>;
      deleteKnowledge: (id: string) => Promise<boolean>;
    };
    enabled: boolean;
    onToggle: (enabled: boolean) => void;
  }

  let { client, enabled, onToggle }: Props = $props();
  const categories: KnowledgeCategory[] = [
    'custom', 'project', 'skill', 'experience', 'internship', 'education',
    'certification', 'achievement', 'goal', 'interview', 'preference',
  ];
  const emptyEntry = (): KnowledgeInput => ({
    title: '', content: '', source: 'Manual entry', category: 'custom', tags: [],
  });
  let draft = $state<KnowledgeInput>(emptyEntry());
  let tags = $state('');
  let documents = $state<KnowledgeDocument[]>([]);
  let opened = $state(false);
  let pending = $state(false);
  let status = $state('');
  let failed = $state(false);
  let confirmingDelete = $state(false);

  function edit(document?: KnowledgeDocument) {
    draft = document ? {
      id: document.id, title: document.title, content: document.content,
      category: document.category, source: document.source, tags: [...document.tags],
    } : emptyEntry();
    tags = draft.tags.join(', ');
    confirmingDelete = false;
  }

  async function run(operation: () => Promise<void>) {
    if (pending) return;
    pending = true;
    failed = false;
    status = '';
    try {
      await operation();
    } catch (error) {
      failed = true;
      status = String(error);
    } finally {
      pending = false;
    }
  }

  async function load() {
    documents = await client.listKnowledge();
  }

  async function save() {
    const [document, changed] = await client.saveKnowledge({
      ...draft, tags: tags.split(',').map((tag) => tag.trim()).filter(Boolean),
    });
    if (!changed) {
      status = `Already stored as “${document.title}”.`;
      return;
    }
    edit(document);
    status = 'Entry saved.';
    await load();
  }

  async function remove() {
    if (!draft.id) return;
    await client.deleteKnowledge(draft.id);
    edit();
    status = 'Entry deleted.';
    await load();
  }

  async function importDraft(file: File) {
    if (!/\.(txt|md|markdown|json)$/i.test(file.name) || file.size > 512 * 1024) {
      throw new Error('Choose a text, Markdown or JSON file up to 512 KiB.');
    }
    const text = await file.text();
    edit();
    draft.title = file.name.slice(0, 160);
    draft.source = file.name;
    draft.content = text;
    status = 'Review the imported text and save it to keep an entry.';
  }
</script>

<details
  class="space-y-3 border-t border-white/10 pt-3"
  bind:open={opened}
  ontoggle={() => { if (opened) void run(load); }}
>
  <summary class="cursor-pointer font-medium">Personal knowledge</summary>
  <label class="flex items-center gap-2">
    <input type="checkbox" checked={enabled} onchange={(event) => onToggle(event.currentTarget.checked)} />
    Use relevant entries in chat and voice answers
  </label>
  <p class="text-[11px] text-slate-400">Entries are saved locally. When enabled, matching excerpts may be sent to the selected AI provider.</p>
  <fieldset disabled={pending} class="space-y-2">
    <label class="block">
      Stored entry
      <select class="knowledge-field" value={draft.id ?? ''} onchange={(event) =>
        edit(documents.find((document) => document.id === event.currentTarget.value))}>
        <option value="">New entry</option>
        {#each documents as document (document.id)}
          <option value={document.id}>{document.title}</option>
        {/each}
      </select>
    </label>
    <label class="block text-[11px]">
      Import a text, Markdown or JSON file
      <input class="block w-full" type="file" accept=".txt,.md,.markdown,.json" onchange={(event) => {
        const input = event.currentTarget;
        const file = input.files?.[0];
        input.value = '';
        if (file) void run(() => importDraft(file));
      }} />
    </label>
    <div class="grid grid-cols-2 gap-2">
      <label>Title<input class="knowledge-field" maxlength="160" bind:value={draft.title} /></label>
      <label>Category
        <select class="knowledge-field" bind:value={draft.category}>
          {#each categories as category (category)}<option value={category}>{category}</option>{/each}
        </select>
      </label>
      <label>Source<input class="knowledge-field" maxlength="320" bind:value={draft.source} /></label>
      <label>Tags<input class="knowledge-field" maxlength="500" bind:value={tags} /></label>
    </div>
    <label class="block">Content<textarea class="knowledge-field" rows="4" bind:value={draft.content}></textarea></label>
    <div class="flex flex-wrap gap-3">
      <button class="text-emerald-200" type="button" disabled={!draft.title.trim() || !draft.content.trim()} onclick={() => void run(save)}>Save entry</button>
      {#if draft.id}
        {#if confirmingDelete}
          <button class="text-rose-300" type="button" onclick={() => void run(remove)}>Confirm deletion</button>
          <button type="button" onclick={() => (confirmingDelete = false)}>Cancel</button>
        {:else}
          <button class="text-rose-300" type="button" onclick={() => (confirmingDelete = true)}>Delete entry</button>
        {/if}
      {/if}
    </div>
  </fieldset>
  <p role="status" class={failed ? 'text-xs text-rose-300' : 'text-xs text-slate-300'}>{status}</p>
</details>

<style>
  .knowledge-field {
    display: block;
    width: 100%;
    border: 1px solid rgb(255 255 255 / 15%);
    border-radius: .5rem;
    background: #10171e;
    color: #e2e8f0;
    padding: .35rem .55rem;
  }
</style>
