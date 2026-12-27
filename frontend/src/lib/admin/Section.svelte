<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { oidcErrorMessage } from '#lib/api/messages.ts';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { resume } from '#lib/sso/resume.ts';
	import InsecureNotice from './InsecureNotice.svelte';
	import { Notice, TopBar } from '#lib/ui/index.ts';

	/** A page of the administration. */
	let { title, children }: { title: string; children: Snippet } = $props();

	// Back from the provider after a step-up; the switches for sharing say it themselves (see resume.ts).
	const asked = resume.peek() !== null;
	const refused = page.url.searchParams.get('oidc_error');
	const confirmed = page.url.searchParams.get('oidc') === 'reauthenticated';

	const back = backTo('/admin', { from: ['/admin'] });
</script>

<main class="page">
	<TopBar {title} onback={back} backLabel={m.action_back()} section />
	<InsecureNotice />
	{#if refused && !asked}<Notice>{oidcErrorMessage(refused)}</Notice>{/if}
	{#if confirmed && !asked}<Notice tone="info">{m.sso_reauthenticated_notice()}</Notice>{/if}
	{@render children()}
</main>
