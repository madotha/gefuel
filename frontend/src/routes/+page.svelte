<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, Cell, LanguageSwitch, ListGroup, Notice, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	async function logout() {
		// Even if the server cannot be reached, leave: the login page says what is wrong.
		await api.logout().catch(() => undefined);
		lastLogin.failedCodeAttempts = 0;
		await goto(resolve('/login'), { invalidateAll: true });
	}
</script>

<main class="page">
	<TopBar title={m.home_title()} />

	{#if lastLogin.failedCodeAttempts > 0}
		<Notice>{m.home_failed_code_attempts({ count: String(lastLogin.failedCodeAttempts) })}</Notice>
	{/if}

	<Notice tone="info">{m.home_empty()}</Notice>

	{#if data.me}
		<ListGroup header={m.home_account_title()}>
			<Cell label={m.home_signed_in_as()} value={data.me.username} />
			<Cell><a class="cell-link" href={resolve('/settings')}>{m.home_settings()}</a></Cell>
			{#if data.me.is_admin}
				<Cell><a class="cell-link" href={resolve('/admin')}>{m.home_admin()}</a></Cell>
			{/if}
		</ListGroup>
		<div class="actions">
			<Button variant="plain" onclick={logout}>{m.action_logout()}</Button>
		</div>
	{/if}

	<LanguageSwitch />
</main>

<style>
	.cell-link {
		display: flex;
		align-items: center;
		flex: 1;
		min-height: var(--tap);
		color: var(--accent);
		text-decoration: none;
	}
</style>
