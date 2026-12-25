// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { expect, it, vi } from 'vitest';
import PersonalKnowledge from '../components/PersonalKnowledge.svelte';
import type { KnowledgeDocument, KnowledgeInput } from './types';

it('reviews, updates and deletes knowledge through explicit controls', async () => {
  const container = document.createElement('div');
  document.body.appendChild(container);
  const entry: KnowledgeDocument = {
    id: 'entry-1', title: 'Queue work', content: 'Rust queue project', source: 'Project notes',
    category: 'project', tags: ['rust'], updatedAtMs: 1, contentHash: 'test-fixture',
  };
  let documents = [entry];
  const listKnowledge = vi.fn(async () => documents);
  const saveKnowledge = vi.fn(async (input: KnowledgeInput): Promise<[KnowledgeDocument, boolean]> => {
    const updated = { ...entry, ...input, id: entry.id };
    documents = [updated];
    return [updated, true];
  });
  const deleteKnowledge = vi.fn(async (id: string) => {
    documents = documents.filter((document) => document.id !== id);
    return true;
  });
  const onToggle = vi.fn();
  const instance = mount(PersonalKnowledge, {
    target: container,
    props: { client: { listKnowledge, saveKnowledge, deleteKnowledge }, enabled: false, onToggle },
  });
  flushSync();
  const details = container.querySelector('details')!;
  details.open = true;
  details.dispatchEvent(new Event('toggle'));
  await vi.waitFor(() => expect(container.querySelector('option[value="entry-1"]')).toBeTruthy());

  const select = container.querySelector('select')!;
  select.value = entry.id;
  select.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
  const content = container.querySelector('textarea')!;
  expect(content.value).toBe(entry.content);
  content.value = 'Rust queue performance notes';
  content.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  const button = (name: string) => [...container.querySelectorAll('button')].find((item) => item.textContent?.trim() === name)!;
  button('Save entry').click();
  await vi.waitFor(() => expect(container.querySelector('[role="status"]')?.textContent).toBe('Entry saved.'));
  expect(saveKnowledge).toHaveBeenCalledWith(expect.objectContaining({ id: entry.id, content: content.value, source: entry.source }));

  button('Delete entry').click();
  flushSync();
  expect(deleteKnowledge).not.toHaveBeenCalled();
  button('Confirm deletion').click();
  await vi.waitFor(() => expect(container.querySelector('option[value="entry-1"]')).toBeNull());
  expect(deleteKnowledge).toHaveBeenCalledWith(entry.id);
  expect(onToggle).not.toHaveBeenCalled();
  await unmount(instance);
  container.remove();
});
