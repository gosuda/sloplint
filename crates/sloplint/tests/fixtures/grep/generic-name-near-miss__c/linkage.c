typedef int unary_fn(int);

static int process(int value);
static int manage(void), perform(int value);
static unary_fn helper;

int process(int value)
{
	return value * 2;
}

extern int perform(int value);
int perform(int value)
{
	return manage() + value;
}

int manage(void)
{
	return 1;
}

int helper(int value)
{
	return process(value);
}

#ifndef LINKAGE_H
#define LINKAGE_H
static int (*util(void))(int);
int (*util(void))(int)
{
	return helper;
}
#endif

int linkage_total(void)
{
	return perform(1) + (util() != 0);
}
