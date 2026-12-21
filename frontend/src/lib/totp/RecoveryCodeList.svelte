<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button } from '#lib/ui/index.ts';

	interface Props {
		/** The recovery codes as the server showed them, once. */
		codes: string[];
		/** The user has seen (and kept) them. */
		ondone: () => void;
	}

	let { codes, ondone }: Props = $props();
	let copied = $state('');

	async function copy() {
		copied = '';
		try {
			await navigator.clipboard.writeText(codes.join('\n'));
			copied = m.totp_copied();
		} catch {
			// No clipboard (permission, old browser): the codes are on screen to copy by hand.
		}
	}
</script>

<h2 class="codes-title">{m.totp_codes_title()}</h2>
<p class="page-intro">{m.totp_codes_intro()}</p>
<ol class="codes" aria-label={m.totp_codes_title()}>
	{#each codes as recovery (recovery)}<li><code>{recovery}</code></li>{/each}
</ol>
<div class="copy">
	<Button variant="plain" onclick={copy}>{m.totp_codes_copy()}</Button>
	<span role="status">{copied}</span>
</div>
<div class="actions">
	<Button onclick={ondone}>{m.totp_codes_done()}</Button>
</div>

<style>
	.codes code {
		font-family: var(--font-mono);
		font-size: var(--input-size);
		overflow-wrap: anywhere;
	}
	.copy {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-block: var(--space-2) var(--space-4);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.codes-title {
		margin-top: var(--space-5);
		font-size: var(--text-title);
	}
	.codes {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
		gap: var(--space-2) var(--space-4);
		margin: var(--space-4) 0;
		padding: var(--space-3) var(--space-4) var(--space-3) var(--space-6);
		border-radius: var(--radius);
		background: var(--surface);
	}
</style>
