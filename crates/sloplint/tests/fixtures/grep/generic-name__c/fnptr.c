static int twice(int value)
{
	return value * 2;
}

int (*perform(void))(int)
{
	return twice;
}

void (*helper(int sig, void (*func)(int)))(int)
{
	(void)sig;
	return func;
}
