/** `@username` below a display name; empty when both are the same. */
export const handle = (person: { display_name: string; username: string }): string =>
	person.display_name === person.username ? '' : `@${person.username}`;
