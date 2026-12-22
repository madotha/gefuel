<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { dropDrafts } from '#lib/stops/draft.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, Cell, ListGroup, Logo, Notice, TextField } from '#lib/ui/index.ts';

	// Admins may pick another username in the same step (first run: instead of "admin").
	// Known only right after the login: while the password must change, /me is refused.
	const account = lastLogin.me;

	let current = $state('');
	let next = $state('');
	let repeat = $state('');
	let username = $state('');
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		message = '';
		errors = {};
		if (next !== repeat) {
			errors = { repeat: 'mismatch' };
			return;
		}
		busy = true;
		try {
			await api.changePassword({
				current_password: current,
				new_password: next,
				new_username: username.trim() === '' ? null : username.trim()
			});
			current = next = repeat = '';
			lastLogin.me = null;
			// The layout sends an admin on to the setup, everyone else home.
			await goto(resolve('/'), { invalidateAll: true });
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target === '/login') {
				await goto(resolve('/login'), { invalidateAll: true });
				return;
			}
			errors = fieldErrors(failure);
			message = failureMessage(failure);
		} finally {
			busy = false;
		}
	}

	async function logout() {
		await api.logout().catch(() => undefined);
		dropDrafts();
		toast.dismiss();
		lastLogin.me = null;
		await goto(resolve('/login'), { invalidateAll: true });
	}
</script>

<main class="page">
	<div class="brand"><Logo size={64} /></div>
	<h1 class="page-title">{m.password_title()}</h1>
	<p class="page-intro">{m.password_intro()}</p>

	<form onsubmit={submit}>
		<!-- Lets password managers store the new password under the right name. -->
		<input
			class="visually-hidden"
			type="text"
			name="username"
			autocomplete="username"
			value={account?.username ?? ''}
			readonly
			tabindex="-1"
			aria-hidden="true"
		/>
		<ListGroup>
			<Cell>
				<TextField
					label={m.password_current()}
					type="password"
					bind:value={current}
					autocomplete="current-password"
					error={error('current_password')}
					required
				/>
			</Cell>
			<Cell>
				<TextField
					label={m.password_new()}
					type="password"
					bind:value={next}
					autocomplete="new-password"
					minlength={12}
					maxlength={128}
					error={error('new_password')}
					required
				/>
			</Cell>
			<Cell>
				<TextField
					label={m.password_repeat()}
					type="password"
					bind:value={repeat}
					autocomplete="new-password"
					error={errors.repeat ? m.field_password_mismatch() : undefined}
					required
				/>
			</Cell>
		</ListGroup>

		{#if account?.is_admin}
			<ListGroup>
				<Cell>
					<TextField
						label={m.password_username()}
						bind:value={username}
						autocomplete="off"
						autocapitalize="none"
						spellcheck="false"
						maxlength={64}
						hint={m.password_username_hint({ username: account.username })}
						error={error('new_username')}
					/>
				</Cell>
			</ListGroup>
		{/if}

		{#if message}<Notice>{message}</Notice>{/if}

		<div class="actions">
			<Button type="submit" disabled={busy}>{m.password_submit()}</Button>
			<Button variant="tinted" onclick={logout}>{m.action_logout()}</Button>
		</div>
	</form>
</main>
