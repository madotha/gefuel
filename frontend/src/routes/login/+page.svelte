<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { gate } from '#lib/gate.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, Cell, LanguageSwitch, ListGroup, Notice, TextField } from '#lib/ui/index.ts';

	let { data } = $props();

	let username = $state('');
	let password = $state('');
	let busy = $state(false);
	let message = $state('');

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		try {
			const me = await api.login({ username, password });
			password = '';
			lastLogin.me = me;
			await goto(resolve(gate('/login', me, null) ?? '/'), { invalidateAll: true });
		} catch (error) {
			message = failureMessage(failureOf(error));
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<h1 class="page-title">{m.login_title()}</h1>
	<p class="page-intro">
		{m.login_intro({ instance: data.instance?.instance_name ?? m.app_name() })}
	</p>

	<form onsubmit={submit}>
		<ListGroup>
			<Cell>
				<TextField
					label={m.login_username()}
					bind:value={username}
					name="username"
					autocomplete="username"
					autocapitalize="none"
					spellcheck="false"
					enterkeyhint="next"
					required
				/>
			</Cell>
			<Cell>
				<TextField
					label={m.login_password()}
					type="password"
					bind:value={password}
					name="password"
					autocomplete="current-password"
					enterkeyhint="go"
					required
				/>
			</Cell>
		</ListGroup>

		{#if message}<Notice>{message}</Notice>{/if}

		<div class="actions">
			<Button type="submit" disabled={busy}>{m.login_submit()}</Button>
		</div>
	</form>

	<LanguageSwitch />
</main>
