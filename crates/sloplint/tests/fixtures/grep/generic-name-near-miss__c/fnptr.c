int (*process)(int);

int apply_rule(int (*handle)(int), int value)
{
	return handle(value);
}

static int (*helper(void))(int)
{
	return 0;
}
