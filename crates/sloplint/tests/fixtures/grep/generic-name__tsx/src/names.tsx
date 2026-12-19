export function handle(): void {
}
export function process(): void {
}
export const ProcessData = (<T,>({ value }: { value: T }) => <b>{String(value)}</b>);
export const Helper = (<T extends string>({ text }: { text: T }) => <i>{text}</i>) satisfies (props: { text: string }) => unknown;
